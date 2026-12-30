mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use larksuite_oapi_sdk_rs::dpop::{DPoPBinding, DPoPKey};
use larksuite_oapi_sdk_rs::service::agent::{
    AgentFailure, CreateSessionEventReqBody, CreateSessionReqBody, Event, MessageStatus,
    StreamOptions,
};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, RequestOption};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::time::timeout;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::writer::MakeWriterExt;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_gated_chunked_body,
    mock_server_with_requests, success,
};

const SSE: &str = "Content-Type: text/event-stream; charset=utf-8\r\n";

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_retries(3)
        .log_req_at_debug()
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("user".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn conversation_keeps_query_and_reply_ids_separate() {
    let query = json!({"id":"q","role":"user"});
    let reply = json!({"id":"a","role":"assistant","reply_id":"q","status":"in_progress"});
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"id":"s/1","status":"idle"})),
        success(json!({"messages":[query]})),
        success(json!({"messages":[reply]})),
        success(
            json!({"message":{"id":"a","status":"cancelled","items":[{"type":"future","x":1}]}}),
        ),
        success(json!({"id":"s2","messages":[query]})),
    ])
    .await;
    let api = client(addr);
    let agent = api.agent();
    let session = agent
        .session
        .create(&CreateSessionReqBody::new("first"), &user())
        .await
        .unwrap();
    let data = session.data.unwrap();
    let sid = data.id.as_deref().unwrap();
    assert_eq!(data.status.as_deref(), Some("idle"));
    assert!(data.messages.is_none());
    let send = CreateSessionEventReqBody::new("second", vec![Event::text("private question")]);
    let accepted = agent
        .session_event
        .create(sid, &send, &user())
        .await
        .unwrap();
    let messages = accepted.data.unwrap().messages.unwrap();
    assert_eq!(messages[0].id.as_deref(), Some("q"));
    let interrupt = CreateSessionEventReqBody::new("third", vec![Event::interrupt("a")]);
    let snapshot = agent
        .session_event
        .create(sid, &interrupt, &user())
        .await
        .unwrap();
    let messages = snapshot.data.unwrap().messages.unwrap();
    assert_eq!(messages[0].reply_id.as_deref(), Some("q"));
    assert_eq!(messages[0].status, Some(MessageStatus::InProgress));
    let response = agent
        .session_message
        .get(sid, "a?#", &user())
        .await
        .unwrap();
    let message = response.data.unwrap().message.unwrap();
    assert_eq!(message.status, Some(MessageStatus::Cancelled));
    assert_eq!(message.items.unwrap()[0]["x"], 1);
    let initial = CreateSessionReqBody::new("fourth")
        .name("private name")
        .initial_events(vec![Event::text("hello")]);
    let session = agent.session.create(&initial, &user()).await.unwrap();
    assert_eq!(
        session.data.unwrap().messages.unwrap()[0].id.as_deref(),
        Some("q")
    );
    server.abort();
    let requests = requests.lock().unwrap();
    check(
        &requests[0],
        "POST /open-apis/agent/v1/sessions",
        "user",
        Some(json!({"uuid":"first"})),
    );
    check(
        &requests[1],
        "POST /open-apis/agent/v1/sessions/s%2F1/events",
        "user",
        Some(
            json!({"uuid":"second","events":[{"type":"user.message","contents":[{"type":"text","text":"private question"}]}]}),
        ),
    );
    check(
        &requests[2],
        "POST /open-apis/agent/v1/sessions/s%2F1/events",
        "user",
        Some(json!({"uuid":"third","events":[{"type":"user.interrupt","message_id":"a"}]})),
    );
    check(
        &requests[3],
        "GET /open-apis/agent/v1/sessions/s%2F1/messages/a%3F%23",
        "user",
        None,
    );
    check(
        &requests[4],
        "POST /open-apis/agent/v1/sessions",
        "user",
        Some(
            json!({"uuid":"fourth","name":"private name","initial_events":[{"type":"user.message","contents":[{"type":"text","text":"hello"}]}]}),
        ),
    );
}

#[tokio::test]
async fn first_frame_arrives_before_eof_and_cancelling_a_read_preserves_partial_data() {
    let (addr, server, requests, release) = mock_server_with_gated_chunked_body(
        200, SSE,
        "\u{feff}: ping\r\nid: assistant:9\r\nevent: text.delta\r\ndata: 中文\r\ndata: second\r\nretry: 1200\r\n\r\ndata: par",
        vec!["tial\r\r", "id:\ndata:\n\ndata: incomplete"],
    ).await;
    let api = client(addr);
    let options = StreamOptions::default();
    let mut stream = timeout(Duration::from_secs(3), async {
        let mut stream = api
            .agent()
            .session_event
            .stream("s/1", "q?#", &options, &user())
            .await
            .unwrap();
        let frame = stream.next_event().await.unwrap().unwrap();
        assert_eq!(frame.event, "text.delta");
        assert_eq!(frame.data, "中文\nsecond");
        assert_eq!(frame.id.as_deref(), Some("assistant:9"));
        assert_eq!(stream.last_event_id(), "assistant:9");
        assert_eq!(stream.retry(), Some(Duration::from_millis(1200)));
        stream
    })
    .await
    .expect("first frame blocked on an open body");
    assert!(
        timeout(Duration::from_millis(25), stream.next_event())
            .await
            .is_err()
    );
    release.send(()).unwrap();
    let frame = stream.next_event().await.unwrap().unwrap();
    assert_eq!(frame.data, "partial");
    assert_eq!(frame.event, "message");
    assert_eq!(frame.id, None);
    assert_eq!(stream.last_event_id(), "assistant:9");
    let reset = stream.next_event().await.unwrap().unwrap();
    assert_eq!(reset.id.as_deref(), Some(""));
    assert_eq!(reset.data, "");
    assert!(stream.last_event_id().is_empty());
    assert!(stream.next_event().await.unwrap().is_none());
    server.await.unwrap();
    let requests = requests.lock().unwrap();
    check(
        &requests[0],
        "GET /open-apis/agent/v1/sessions/s%2F1/events/q%3F%23",
        "user",
        None,
    );
    assert!(requests[0].contains("accept: text/event-stream\r\n"));
    assert!(!requests[0].contains("last-event-id:"));
}

#[tokio::test]
async fn explicit_resume_uses_the_whole_checkpoint_and_close_does_not_interrupt() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(200, SSE, "id: a:7:part\ndata: first\n\ndata: buffered\n\n"),
        http_response_with_headers(200, SSE, "id: a:8\n\nevent: message.failed\ndata: {}\n\n"),
    ])
    .await;
    let api = client(addr);
    let events = api.agent().session_event;
    let mut options = StreamOptions::default();
    let mut stream = events
        .stream("s", "query", &options, &user())
        .await
        .unwrap();
    let first = stream.next_event().await.unwrap().unwrap();
    options.last_event_id = first.id.unwrap();
    stream.close();
    stream.close();
    assert!(stream.next_event().await.unwrap().is_none());
    let mut stream = events
        .stream("s", "query", &options, &user())
        .await
        .unwrap();
    assert_eq!(stream.last_event_id(), "a:7:part");
    let frame = stream.next_event().await.unwrap().unwrap();
    assert_eq!(frame.event, "message.failed");
    assert_eq!(frame.id, None);
    assert_eq!(stream.last_event_id(), "a:8");
    assert!(stream.next_event().await.unwrap().is_none());
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[1],
        "GET /open-apis/agent/v1/sessions/s/events/query",
        "user",
        None,
    );
    assert!(requests[1].contains("last-event-id: a:7:part\r\n"));
}

#[tokio::test]
async fn close_and_drop_release_an_open_http_connection() {
    for explicit in [true, false] {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            common::read_request(&mut BufReader::new(&mut socket))
                .await
                .unwrap();
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n9\r\ndata: x\n\n\r\n").await.unwrap();
            assert_eq!(socket.read(&mut [0]).await.unwrap(), 0);
        });
        let api = client(addr);
        let mut stream = api
            .agent()
            .session_event
            .stream("s", "q", &StreamOptions::default(), &user())
            .await
            .unwrap();
        assert!(stream.next_event().await.unwrap().is_some());
        if explicit {
            stream.close();
        } else {
            drop(stream);
        }
        timeout(Duration::from_secs(3), server)
            .await
            .expect("connection stayed open")
            .unwrap();
    }
}

#[tokio::test]
async fn stream_limits_fail_once_and_stop_reading() {
    for reason in [
        AgentFailure::IdleTimeout,
        AgentFailure::TotalTimeout,
        AgentFailure::EventTooLarge,
    ] {
        let (addr, server, requests, _release) =
            mock_server_with_gated_chunked_body(200, SSE, ": ping\ndata: private", vec!["\n\n"])
                .await;
        let mut options = StreamOptions::default();
        match reason {
            AgentFailure::IdleTimeout => options.idle_timeout = Duration::from_millis(40),
            AgentFailure::TotalTimeout => options.total_timeout = Duration::from_millis(250),
            _ => options.max_event_bytes = 16,
        }
        let mut stream = client(addr)
            .agent()
            .session_event
            .stream("s", "q", &options, &user())
            .await
            .unwrap();
        let failure = timeout(Duration::from_secs(2), stream.next_event())
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(failure.agent_failure(), Some(&reason));
        assert!(stream.next_event().await.unwrap().is_none());
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }
}

#[tokio::test]
async fn opening_deadline_and_wrong_responses() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api = client(listener.local_addr().unwrap());
    let mut options = StreamOptions::default();
    options.open_timeout = Duration::from_millis(40);
    let error = api
        .agent()
        .session_event
        .stream("s", "q", &options, &user())
        .await
        .unwrap_err();
    assert_eq!(error.agent_failure(), Some(&AgentFailure::OpenTimeout));
    let (addr, server, _) = mock_server_with_requests(vec![
        http_response_with_headers(200, "Content-Type: text/event-streaming\r\n", "private"),
        http_response_with_headers(403, SSE, "private"),
        http_response(200, r#"{"code":0,"data":{}}"#),
        http_response_with_headers(200, SSE, "data: ok\n\n")
            .replace("Content-Length: 10", "Content-Length: 50"),
    ])
    .await;
    let api = client(addr);
    let events = api.agent().session_event;
    for reason in [
        AgentFailure::MediaType,
        AgentFailure::HttpStatus,
        AgentFailure::MediaType,
    ] {
        let error = events
            .stream("s", "q", &StreamOptions::default(), &user())
            .await
            .unwrap_err();
        assert_eq!(error.agent_failure(), Some(&reason));
        assert!(!format!("{error:?}").contains("private"));
    }
    let mut stream = events
        .stream("s", "q", &StreamOptions::default(), &user())
        .await
        .unwrap();
    assert_eq!(stream.next_event().await.unwrap().unwrap().data, "ok");
    assert_eq!(
        stream.next_event().await.unwrap_err().agent_failure(),
        Some(&AgentFailure::Read)
    );
    server.abort();
}

#[test]
fn statuses_extensions_and_explicit_empty_initial_batch_are_preserved() {
    for (raw, expected) in [
        ("completed", MessageStatus::Completed),
        ("failed", MessageStatus::Failed),
        ("future", MessageStatus::Unknown("future".into())),
    ] {
        assert_eq!(
            serde_json::from_value::<MessageStatus>(json!(raw)).unwrap(),
            expected
        );
    }
    assert_eq!(
        json!(CreateSessionReqBody::new("id").initial_events(vec![])),
        json!({"uuid":"id","initial_events":[]})
    );
    let event = Event::Message {
        contents: vec![json!({"type":"future","extra":true}).into()],
    };
    assert_eq!(json!(event)["contents"][0]["extra"], true);
}

#[tokio::test]
async fn invalid_credentials_inputs_and_cursor_never_reach_the_network() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let api = client(addr);
    let mut headers = http::HeaderMap::new();
    headers.insert(
        "authorization",
        http::HeaderValue::from_static("Bearer override"),
    );
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    let session = CreateSessionReqBody::new("one");
    let send = CreateSessionEventReqBody::new("two", vec![Event::text("hi")]);
    let mut options = StreamOptions::default();
    for (client, option) in [
        (&api, RequestOption::default()),
        (
            &api,
            RequestOption {
                tenant_access_token: Some("tenant".into()),
                ..Default::default()
            },
        ),
        (
            &api,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..Default::default()
            },
        ),
        (
            &api,
            RequestOption {
                headers: Some(headers),
                ..user()
            },
        ),
        (
            &api,
            RequestOption {
                file_download: true,
                ..user()
            },
        ),
        (&overridden, user()),
    ] {
        let agent = client.agent();
        assert!(matches!(
            agent.session.create(&session, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            agent.session_event.create("s", &send, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            agent.session_message.get("s", "q", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            agent
                .session_event
                .stream("s", "q", &options, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let agent = api.agent();
    assert!(
        agent
            .session
            .create(&CreateSessionReqBody::new("  "), &user())
            .await
            .is_err()
    );
    for events in [
        vec![],
        vec![Event::interrupt(" ")],
        vec![Event::Message { contents: vec![] }],
    ] {
        assert!(
            agent
                .session_event
                .create("s", &CreateSessionEventReqBody::new("id", events), &user())
                .await
                .is_err()
        );
    }
    for bad in [" ", ".", ".."] {
        assert!(
            agent
                .session_event
                .create(bad, &send, &user())
                .await
                .is_err()
        );
        assert!(agent.session_message.get("s", bad, &user()).await.is_err());
        assert!(
            agent
                .session_event
                .stream(bad, "q", &options, &user())
                .await
                .is_err()
        );
        assert!(
            agent
                .session_event
                .stream("s", bad, &options, &user())
                .await
                .is_err()
        );
    }
    for cursor in [
        "private\r\nx: leaked".to_owned(),
        "a\0b".to_owned(),
        "x".repeat(8193),
    ] {
        options.last_event_id = cursor;
        let error = agent
            .session_event
            .stream("s", "q", &options, &user())
            .await
            .unwrap_err();
        assert!(!format!("{error:?}").contains("private"));
    }
    options.last_event_id.clear();
    let mut headers = http::HeaderMap::new();
    headers.insert("last-event-id", http::HeaderValue::from_static("conflict"));
    let option = RequestOption {
        headers: Some(headers),
        ..user()
    };
    assert!(
        agent
            .session_event
            .stream("s", "q", &options, &option)
            .await
            .is_err()
    );
    options.max_event_bytes = 0;
    assert!(
        agent
            .session_event
            .stream("s", "q", &options, &user())
            .await
            .is_err()
    );
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn writes_and_stream_opens_never_replay() {
    for response in [
        http_response(504, "{}"),
        http_response_with_headers(307, "Location: /redirect\r\n", ""),
        http_response(
            200,
            r#"{"code":99991663,"msg":"private","data":"unexpected"}"#,
        ),
        http_response(401, r#"{"code":99991663,"msg":"private"}"#),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![response.clone()]).await;
        let api = client(addr);
        let agent = api.agent();
        let session = CreateSessionReqBody::new("first");
        let send = CreateSessionEventReqBody::new("second", vec![Event::text("hi")]);
        for error in [
            agent.session.create(&session, &user()).await.unwrap_err(),
            agent
                .session_event
                .create("s", &send, &user())
                .await
                .unwrap_err(),
            agent
                .session_event
                .stream("s", "q", &StreamOptions::default(), &user())
                .await
                .unwrap_err(),
        ] {
            if response.contains("99991663") {
                assert!(matches!(&error,LarkError::Api(e) if e.code == 99991663));
            }
            assert!(!format!("{error:?} {error}").contains("private"));
        }
        assert_eq!(requests.lock().unwrap().len(), 3);
        server.abort();
    }
}

#[tokio::test]
async fn diagnostics_omit_typed_and_raw_conversations_and_keep_platform_ids() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let test_thread = std::thread::current().id();
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(
                (|| LOGS.make_writer())
                    .with_filter(move |_| std::thread::current().id() == test_thread),
            )
            .finish(),
    )
    .unwrap();
    let denied = http_response_with_headers(
        403,
        "X-Request-Id: safe-id\r\nContent-Type: application/json\r\n",
        r#"{"code":123,"msg":"private-echo","data":"private-data"}"#,
    );
    let mut replies = vec![denied; 5];
    replies.push(success(
        json!({"message":{"id":"private-id","items":"private-invalid"}}),
    ));
    replies.push(http_response(200, r#"{"code":456,"msg":"public-control"}"#));
    let (addr, server, _) = mock_server_with_requests(replies).await;
    let api = client(addr);
    let agent = api.agent();
    let send = CreateSessionEventReqBody::new("private-key", vec![Event::text("private-question")]);
    let mut options = StreamOptions::default();
    options.last_event_id = "private-cursor".into();
    let mut errors = vec![
        agent
            .session_event
            .create("private-session", &send, &user())
            .await
            .unwrap_err(),
        agent
            .session_message
            .get("private-session", "private-query", &user())
            .await
            .unwrap_err(),
        agent
            .session_event
            .stream("private-session", "private-query", &options, &user())
            .await
            .unwrap_err(),
    ];
    for part in ["..", "%2e%2e"] {
        let mut req = ApiReq::new(
            http::Method::GET,
            format!(
                "/gateway/extra/{part}/open-apis/agent/v1/sessions/private-session/messages/private-query"
            ),
        );
        req.supported_access_token_types = vec![AccessTokenType::User];
        errors.push(
            api.raw_request_typed::<serde_json::Value>(&req, &user())
                .await
                .unwrap_err(),
        );
    }
    for err in errors {
        assert!(matches!(&err,LarkError::Api(e) if e.code==123));
        assert!(err.to_string().contains("safe-id"));
        assert!(!format!("{err} {err:?}").contains("private"));
    }
    let err = agent
        .session_message
        .get("s", "q", &user())
        .await
        .unwrap_err();
    assert_eq!(err.agent_failure(), Some(&AgentFailure::InvalidData));
    assert!(!format!("{err:?} {send:?} {options:?}").contains("private"));
    let mut req = ApiReq::new(
        http::Method::GET,
        "/open-apis/agent/v1/sessions/s/messages/q/other",
    );
    req.supported_access_token_types = vec![AccessTokenType::User];
    let other = api
        .raw_request_typed::<serde_json::Value>(&req, &user())
        .await
        .unwrap_err();
    assert!(other.to_string().contains("public-control"));
    server.abort();
    let logs = String::from_utf8(LOGS.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("/open-apis/agent/v1/sessions/:session_id"));
    assert!(!logs.contains("private"), "{logs}");
}

#[tokio::test]
async fn stream_uses_the_resolved_target_for_a_bound_user_token() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response_with_headers(200, SSE, "data: ok\n\n")]).await;
    let api = LarkClient::builder("app", "secret")
        .base_url("https://platform.example")
        .platform_url_resolver(Arc::new(move |logical: &str| {
            assert_eq!(
                logical,
                "https://platform.example/open-apis/agent/v1/sessions/s/events/q"
            );
            Ok(format!("http://{addr}/gateway"))
        }))
        .build()
        .unwrap();
    let option = RequestOption {
        dpop_binding: Some(DPoPBinding::new("user", DPoPKey::generate()).unwrap()),
        ..user()
    };
    let mut stream = api
        .agent()
        .session_event
        .stream("s", "q", &StreamOptions::default(), &option)
        .await
        .unwrap();
    assert_eq!(stream.next_event().await.unwrap().unwrap().data, "ok");
    server.abort();
    let requests = requests.lock().unwrap();
    let request = &requests[0];
    assert!(request.contains("authorization: DPoP user\r\n"));
    let proof = request
        .lines()
        .find_map(|l| l.strip_prefix("dpop: "))
        .unwrap();
    let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(proof.split('.').nth(1).unwrap())
        .unwrap();
    let claims: serde_json::Value = serde_json::from_slice(&payload).unwrap();
    assert_eq!(claims["htu"], format!("http://{addr}/gateway"));
    assert_eq!(claims["htm"], "GET");
}
