mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use larksuite_oapi_sdk_rs::dpop::{DPoPBinding, DPoPKey};
use larksuite_oapi_sdk_rs::service::agent::{
    AgentFailure, CreateFileReqBody, CreateSessionEventReqBody, CreateSessionReqBody, Event,
    HistoryOrder, HistoryQuery, MessageStatus, StreamOptions,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, FormDataBuilder, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::time::timeout;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::writer::MakeWriterExt;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_gated_chunked_body,
    mock_server_with_requests, read_request_parts, success,
};

const SSE: &str = "Content-Type: text/event-stream; charset=utf-8\r\n";

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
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

fn upload() -> CreateFileReqBody {
    CreateFileReqBody::new("private-key", "private.txt", b"private-content".to_vec())
}

fn raw_upload() -> ApiReq {
    let mut req = ApiReq::new(
        http::Method::POST,
        "/gateway/open-apis/agent/v1/extra/%2e%2e/files",
    );
    req.supported_access_token_types = vec![AccessTokenType::User];
    req.body = Some(
        FormDataBuilder::new()
            .field("uuid", "private-key")
            .file(
                "file",
                "private.txt",
                b"private-content".to_vec(),
                None::<String>,
            )
            .into_body(),
    );
    req
}

#[tokio::test]
async fn file_upload_preserves_bytes_and_independent_filename_fields() {
    let data = b"\x00\xff\r\n";
    for (part, name) in [
        ("original.txt", None),
        ("original.txt", Some("")),
        ("original.txt", Some("报告.txt")),
        ("unknown-file", Some("report.txt")),
    ] {
        let mut upload = CreateFileReqBody::new("private-key", part, data.to_vec());
        if let Some(name) = name {
            upload = upload.filename(name);
        }
        assert!(!format!("{upload:?}").contains("private"));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = client(listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let request = read_request_parts(&mut BufReader::new(&mut stream))
                .await
                .unwrap();
            stream.write_all(success(json!({
                "uri":"private-uri/a+b%20", "filename":"private.txt", "content_type":"text/plain",
                "category":"future", "size":4, "sha256":"private-hash", "created_at":"2026-12-30T10:00:00Z"
            })).as_bytes()).await.unwrap();
            request
        });
        let response = api.agent().file.create(upload, &user()).await.unwrap();
        let (headers, body) = server.await.unwrap();
        assert!(!format!("{response:?}").contains("private"));
        let file = response.data.unwrap();
        assert!(!format!("{file:?}").contains("private"));
        assert_eq!(file.uri.as_deref(), Some("private-uri/a+b%20"));
        assert_eq!(file.filename.as_deref(), Some("private.txt"));
        assert_eq!(file.content_type.as_deref(), Some("text/plain"));
        assert_eq!(file.category.as_deref(), Some("future"));
        assert_eq!(file.size, Some(4));
        assert_eq!(file.sha256.as_deref(), Some("private-hash"));
        assert_eq!(file.created_at.as_deref(), Some("2026-12-30T10:00:00Z"));
        assert!(headers.starts_with("POST /open-apis/agent/v1/files HTTP/1.1\r\n"));
        assert!(headers.contains("authorization: Bearer user\r\n"));
        let boundary = headers
            .lines()
            .find_map(|line| line.strip_prefix("content-type: multipart/form-data; boundary="))
            .unwrap()
            .trim_matches('"');
        let text = String::from_utf8_lossy(&body);
        assert_eq!(
            text.matches(&format!("--{boundary}")).count(),
            3 + usize::from(name.is_some())
        );
        assert!(text.contains("name=\"uuid\"\r\n\r\nprivate-key\r\n"));
        if let Some(name) = name {
            assert!(text.contains(&format!("name=\"filename\"\r\n\r\n{name}\r\n")));
        } else {
            assert!(!text.contains("name=\"filename\""));
        }
        assert!(text.contains(&format!("name=\"file\"; filename=\"{part}\"")));
        let mut ending = b"\r\n\r\n".to_vec();
        ending.extend_from_slice(data);
        ending.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        assert!(body.ends_with(&ending));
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
        let query = HistoryQuery::new();
        for error in [
            agent.file.create(upload(), &option).await.unwrap_err(),
            agent.session.list(&query, &option).await.unwrap_err(),
            agent.session.get("s", &option).await.unwrap_err(),
            agent
                .session
                .modify("s", "name", &option)
                .await
                .unwrap_err(),
            agent.session.delete("s", &option).await.unwrap_err(),
            agent
                .session_message
                .list("s", &query, &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(error, LarkError::IllegalParam(_)));
        }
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
    for body in [
        CreateFileReqBody::new(" ", "a.txt", vec![1]),
        CreateFileReqBody::new("key", "a.txt", vec![]),
        CreateFileReqBody::new("key", "../private.txt", vec![1]).filename("a.txt"),
        CreateFileReqBody::new("key", "private\".txt", vec![1]),
        CreateFileReqBody::new("key", "private\r\n.txt", vec![1]),
        CreateFileReqBody::new("key", "private", vec![1]),
        upload().filename("private\\a.txt"),
        upload().filename("private\0.txt"),
        upload().filename("private."),
    ] {
        let error = agent.file.create(body, &user()).await.unwrap_err();
        assert!(matches!(error, LarkError::IllegalParam(_)));
        assert!(!format!("{error:?}").contains("private"));
    }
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
    for size in [-1, 0, 101] {
        let query = HistoryQuery::new().page_size(size);
        assert!(agent.session.list(&query, &user()).await.is_err());
        assert!(
            agent
                .session_message
                .list("s", &query, &user())
                .await
                .is_err()
        );
    }
    let ascending = HistoryQuery::new().order(HistoryOrder::Asc);
    assert!(agent.session.list(&ascending, &user()).await.is_err());
    for bad in [" ", ".", ".."] {
        assert!(agent.session.get(bad, &user()).await.is_err());
        assert!(agent.session.modify(bad, "", &user()).await.is_err());
        assert!(agent.session.delete(bad, &user()).await.is_err());
        assert!(
            agent
                .session_message
                .list(bad, &ascending, &user())
                .await
                .is_err()
        );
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
            agent.file.create(upload(), &user()).await.unwrap_err(),
            agent.session.create(&session, &user()).await.unwrap_err(),
            agent.session.modify("s", "new", &user()).await.unwrap_err(),
            agent.session.delete("s", &user()).await.unwrap_err(),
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
        assert_eq!(requests.lock().unwrap().len(), 6);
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
    let history_routes = [
        (http::Method::GET, ""),
        (http::Method::GET, "/private-session"),
        (http::Method::GET, "/private-session/messages"),
        (http::Method::PATCH, "/private-session"),
        (http::Method::DELETE, "/private-session"),
    ];
    let mut replies = vec![denied; 7 + 2 * history_routes.len()];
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
    let query = HistoryQuery::new().page_token("private-cursor");
    assert!(!format!("{query:?}").contains("private"));
    let mut errors = vec![
        agent.file.create(upload(), &user()).await.unwrap_err(),
        api.raw_request_typed::<serde_json::Value>(&raw_upload(), &user())
            .await
            .unwrap_err(),
        agent.session.list(&query, &user()).await.unwrap_err(),
        agent
            .session
            .get("private-session", &user())
            .await
            .unwrap_err(),
        agent
            .session
            .modify("private-session", "private-name", &user())
            .await
            .unwrap_err(),
        agent
            .session
            .delete("private-session", &user())
            .await
            .unwrap_err(),
        agent
            .session_message
            .list("private-session", &query, &user())
            .await
            .unwrap_err(),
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
    for (method, suffix) in history_routes {
        let mut req = ApiReq::new(
            method,
            format!("/gateway/extra/../open-apis/agent/v1/tmp/%2e%2e/sessions{suffix}"),
        );
        req.supported_access_token_types = vec![AccessTokenType::User];
        req.query_params.set("page_token", "private-cursor");
        errors.push(
            api.raw_request_typed::<serde_json::Value>(&req, &user())
                .await
                .unwrap_err(),
        );
    }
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
    assert!(logs.contains("/open-apis/agent/v1/sessions/:session_id/messages"));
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

#[tokio::test]
async fn raw_agent_writes_never_replay() {
    for response in [
        http_response(504, "{}"),
        http_response_with_headers(307, "Location: /redirect\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"private-echo"}"#),
    ] {
        let token_rejected = response.contains("99991663");
        let (addr, server, requests) = mock_server_with_requests(vec![response]).await;
        let api = client(addr);
        let path = "/gateway/open-apis/agent/v1/sessions/extra/%2e%2e/s";
        for mut req in [
            ApiReq::new(http::Method::PATCH, path),
            ApiReq::new(http::Method::DELETE, path),
            raw_upload(),
        ] {
            req.supported_access_token_types = vec![AccessTokenType::User];
            if req.http_method == http::Method::PATCH {
                req.body = Some(ReqBody::json(&json!({"name":"new"})).unwrap());
            }
            let error = api
                .raw_request_typed::<serde_json::Value>(&req, &user())
                .await
                .unwrap_err();
            assert!(!format!("{error:?} {error}").contains("private-"));
            let raw = api.raw_request(&req, &user()).await;
            if token_rejected {
                assert!(matches!(error, LarkError::Api(e) if e.code == 99991663));
                assert!(
                    String::from_utf8(raw.unwrap().raw_body)
                        .unwrap()
                        .contains("private-echo")
                );
            } else {
                assert!(raw.is_err());
            }
        }
        server.abort();
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 6);
        for request in &sent[4..] {
            assert!(request.starts_with("POST /gateway/open-apis/agent/v1/extra/%2e%2e/files "));
            assert!(request.contains("private-content"));
        }
        for (i, request) in sent[..4].iter().enumerate() {
            let (method, body) = if i < 2 {
                ("PATCH", Some(json!({"name":"new"})))
            } else {
                ("DELETE", None)
            };
            check(
                request,
                &format!("{method} /gateway/open-apis/agent/v1/sessions/extra/%2e%2e/s"),
                "user",
                body,
            );
        }
    }
}

#[tokio::test]
async fn sessions_keep_nested_metadata_and_distinguish_clear_from_archive() {
    let session = json!({"id":"s/雪%","name":"private-name","status":"requires_action",
        "created_at":"2026-12-01T00:00:00Z","updated_at":"2026-12-02T00:00:00Z"});
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"sessions":[session],"has_more":false})),
        success(json!({"session":session})),
        success(json!({"session":{"name":"new"}})),
        success(json!({"session":{"name":""}})),
        http_response(200, r#"{"code":0}"#),
        http_response(
            200,
            r#"{"code":404001,"msg":"private-archived","data":"unexpected"}"#,
        ),
    ])
    .await;
    let api = client(addr);
    let sessions = api.agent().session;
    let page = sessions.list(&HistoryQuery::new(), &user()).await.unwrap();
    assert!(!format!("{page:?} {:?}", page.data).contains("private-"));
    let summary = page.data.unwrap().sessions.unwrap().pop().unwrap();
    assert_eq!(summary.status.as_deref(), Some("requires_action"));
    assert!(!format!("{summary:?}").contains("private-"));
    let id = summary.id.unwrap();
    let detail = sessions
        .get(&id, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .session
        .unwrap();
    assert_eq!(detail.name.as_deref(), Some("private-name"));
    assert_eq!(detail.created_at.as_deref(), Some("2026-12-01T00:00:00Z"));
    assert_eq!(detail.updated_at.as_deref(), Some("2026-12-02T00:00:00Z"));
    for name in ["new", ""] {
        let changed = sessions.modify(&id, name, &user()).await.unwrap();
        assert_eq!(
            changed.data.unwrap().session.unwrap().name.as_deref(),
            Some(name)
        );
    }
    assert!(sessions.delete(&id, &user()).await.unwrap().success());
    let error = sessions.get(&id, &user()).await.unwrap_err();
    assert!(!format!("{error:?} {error}").contains("private-"));
    assert!(matches!(error, LarkError::Api(e) if e.code == 404001));
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 6);
    check(&sent[0], "GET /open-apis/agent/v1/sessions", "user", None);
    let path = "/open-apis/agent/v1/sessions/s%2F%E9%9B%AA%25";
    check(&sent[1], &format!("GET {path}"), "user", None);
    check(
        &sent[2],
        &format!("PATCH {path}"),
        "user",
        Some(json!({"name":"new"})),
    );
    check(
        &sent[3],
        &format!("PATCH {path}"),
        "user",
        Some(json!({"name":""})),
    );
    check(&sent[4], &format!("DELETE {path}"), "user", None);
    check(&sent[5], &format!("GET {path}"), "user", None);
}

#[tokio::test]
async fn history_keeps_order_opaque_cursors_and_partial_replies() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"sessions":[{"id":"s"}],"has_more":true,"page_token":"a+/= &"})),
        success(json!({"sessions":[{"id":"s/2"},{"id":"ignored"}],"has_more":true,"page_token":"more"})),
        success(json!({"messages":[{"id":"q","role":"user","status":"future"}],"has_more":true,"page_token":"a+/= &"})),
        success(json!({"messages":[{"id":"a","role":"assistant","reply_id":"q","status":"in_progress","items":[{"type":"future","seq":1}]}],"has_more":false})),
        success(json!({"messages":[],"has_more":false})),
    ]).await;
    let api = client(addr);
    let agent = api.agent();
    let option = user();
    let query = HistoryQuery::new()
        .order(HistoryOrder::Desc)
        .page_size(100)
        .page_token("seed+");
    let mut sessions = agent.session.list_by_iterator(query, &option).limit(2);
    assert!(requests.lock().unwrap().is_empty());
    assert_eq!(
        sessions.next().await.unwrap().unwrap().id.as_deref(),
        Some("s")
    );
    assert_eq!(sessions.next_page_token(), Some("a+/= &"));
    let id = sessions.next().await.unwrap().unwrap().id.unwrap();
    assert_eq!(id, "s/2");
    assert!(sessions.next().await.unwrap().is_none());
    let mut messages =
        agent
            .session_message
            .list_by_iterator(&id, query.order(HistoryOrder::Asc), &option);
    let first = messages.next().await.unwrap().unwrap();
    assert_eq!(first.status, Some(MessageStatus::Unknown("future".into())));
    assert_eq!(messages.next_page_token(), Some("a+/= &"));
    let reply = messages.next().await.unwrap().unwrap();
    assert_eq!(reply.reply_id, first.id);
    assert_eq!(reply.status, Some(MessageStatus::InProgress));
    assert_eq!(json!(reply.items), json!([{"type":"future","seq":1}]));
    assert!(messages.next().await.unwrap().is_none());
    let empty = agent
        .session_message
        .list(&id, &HistoryQuery::new(), &option)
        .await
        .unwrap();
    assert_eq!(empty.data.unwrap().messages.unwrap().len(), 0);
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 5);
    for (request,target) in sent.iter().zip([
        "GET /open-apis/agent/v1/sessions?order=desc&page_size=100&page_token=seed%2B",
        "GET /open-apis/agent/v1/sessions?order=desc&page_size=100&page_token=a%2B%2F%3D+%26",
        "GET /open-apis/agent/v1/sessions/s%2F2/messages?order=asc&page_size=100&page_token=seed%2B",
        "GET /open-apis/agent/v1/sessions/s%2F2/messages?order=asc&page_size=100&page_token=a%2B%2F%3D+%26",
        "GET /open-apis/agent/v1/sessions/s%2F2/messages",
    ]) {
        check(request,target,"user",None);
        assert!(!request.to_lowercase().contains("last-event-id"));
    }
}

#[tokio::test]
async fn history_stops_on_empty_pages_and_repeated_cursors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"sessions":[],"has_more":true,"page_token":"another"})),
        success(
            json!({"messages":[{"id":"duplicate"}],"has_more":true,"page_token":"private-cursor"}),
        ),
    ])
    .await;
    let api = client(addr);
    let agent = api.agent();
    let option = user();
    let mut sessions = agent.session.list_by_iterator(HistoryQuery::new(), &option);
    assert!(sessions.next().await.unwrap().is_none());
    assert!(sessions.next().await.unwrap().is_none());
    let mut messages = agent.session_message.list_by_iterator(
        "s",
        HistoryQuery::new().page_token("private-cursor"),
        &option,
    );
    let error = messages.next().await.unwrap_err();
    assert!(!format!("{error:?} {error}").contains("private-"));
    assert!(messages.next().await.unwrap().is_none());
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn session_reads_retain_standard_retries() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, "{}"),
        success(json!({"session":{"id":"s"}})),
    ])
    .await;
    let response = client(addr)
        .agent()
        .session
        .get("s", &user())
        .await
        .unwrap();
    assert_eq!(
        response.data.unwrap().session.unwrap().id.as_deref(),
        Some("s")
    );
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    for request in sent.iter() {
        check(request, "GET /open-apis/agent/v1/sessions/s", "user", None);
    }
}
