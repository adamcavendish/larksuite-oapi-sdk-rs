mod common;

use std::sync::Mutex;
use std::time::Duration;

use larksuite_oapi_sdk_rs::service::coworker::{
    AgentFailure, CreateAgentEmployeeSessionReqBody, CreateSessionMessageReqBody, InputBlock,
    PageQuery, StreamOptions,
};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, RequestOption};
use serde_json::json;
use tokio::time::timeout;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::writer::MakeWriterExt;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_gated_chunked_body,
    mock_server_with_requests, success,
};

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

fn tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn session_and_message_creation_distinguish_snapshots_from_deltas() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"session_id":"s/1"})),
        success(json!({"messages":[{"role":"user","message_id":"question"},
            {"role":"assistant","message_id":"a?#","status":"pending","content_blocks":[]}]})),
        success(json!({"message_id":"a?#","role":"assistant","status":"running","create_time":1798000000000_i64,
            "content_blocks":[{"id":"block","type":"text","text":"hello"}]})),
        success(json!({"events":[
            {"event_id":"1","message_id":"a?#","status":"running","content_blocks":[
                {"id":"block","type":"text","delta":"!"},{"id":"step","type":"task","title":"step 1","status":"failed","detail":"private"}]},
            {"event_id":"2","status":"failed","error":{"code":12,"message":"private"}}]})),
        success(json!({"session_id":"s2"})),
    ]).await;
    let api = client(addr);
    let coworker = api.coworker();
    let sessions = coworker.agent_employee_session;
    let messages = coworker.session_message;
    let create = CreateAgentEmployeeSessionReqBody::new().client_token("AbC");
    let sid = sessions
        .create("e/1", &create, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .session_id
        .unwrap();
    let body = CreateSessionMessageReqBody::new(vec![
        InputBlock::text("hi"),
        InputBlock::text(" "),
        InputBlock::text("there"),
    ])
    .client_token("aBc");
    let accepted = messages
        .create(&sid, &body, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .messages
        .unwrap();
    assert_eq!(accepted[0].role.as_deref(), Some("user"));
    assert_eq!(accepted[1].status.as_deref(), Some("pending"));
    let mid = accepted[1].message_id.as_deref().unwrap();
    let snapshot = messages
        .get(&sid, mid, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(snapshot.create_time, Some(1798000000000));
    assert_eq!(
        snapshot.content_blocks.unwrap()[0].text.as_deref(),
        Some("hello")
    );
    let batch = messages.events(&sid, mid, &user()).await.unwrap();
    assert!(batch.success());
    assert!(!format!("{batch:?}").contains("private"));
    let events = batch.data.unwrap().events.unwrap();
    let blocks = events[0].content_blocks.as_ref().unwrap();
    assert_eq!(blocks[0].delta.as_deref(), Some("!"));
    assert_eq!(blocks[1].kind.as_deref(), Some("task"));
    assert_eq!(blocks[1].detail.as_deref(), Some("private"));
    assert_eq!(events[1].error.as_ref().unwrap().code, Some(12));
    assert_eq!(events[1].event_id.as_deref(), Some("2"));
    sessions
        .create("e", &CreateAgentEmployeeSessionReqBody::new(), &tenant())
        .await
        .unwrap();
    server.abort();
    let requests = requests.lock().unwrap();
    check(
        &requests[0],
        "POST /open-apis/coworker/v1/agent_employees/e%2F1/sessions",
        "user",
        Some(json!({"client_token":"AbC"})),
    );
    check(
        &requests[1],
        "POST /open-apis/coworker/v1/sessions/s%2F1/messages",
        "user",
        Some(
            json!({"client_token":"aBc","content_blocks":[{"type":"text","text":"hi"},{"type":"text","text":" "},{"type":"text","text":"there"}]}),
        ),
    );
    check(
        &requests[2],
        "GET /open-apis/coworker/v1/sessions/s%2F1/messages/a%3F%23",
        "user",
        None,
    );
    check(
        &requests[3],
        "GET /open-apis/coworker/v1/sessions/s%2F1/messages/a%3F%23/events",
        "user",
        None,
    );
    check(
        &requests[4],
        "POST /open-apis/coworker/v1/agent_employees/e/sessions",
        "tenant",
        Some(json!({})),
    );
}

#[tokio::test]
async fn history_traverses_opaque_cursors_and_keeps_explicit_false_and_zero() {
    let (addr,server,requests)=mock_server_with_requests(vec![
        success(json!({"sessions":[]})),
        success(json!({"sessions":[]})),
        success(json!({"sessions":[{"session_id":"s","update_time":1798000000000_i64,"last_message":{"status":"future"}}],"has_more":true,"page_token":"a+/= &"})),
        success(json!({"sessions":[{"session_id":"older"}],"has_more":false})),
        success(json!({"messages":[{"message_id":"a"}],"has_more":true,"page_token":"b+"})),
        success(json!({"messages":[{"message_id":"q"}],"has_more":true,"page_token":"c"})),
    ]).await;
    let api = client(addr);
    let coworker = api.coworker();
    let option = tenant();
    let sessions = coworker.agent_employee_session;
    sessions
        .list("e", PageQuery::new(), None, &option)
        .await
        .unwrap();
    sessions
        .list("e", PageQuery::new().page_size(0), Some(false), &option)
        .await
        .unwrap();
    let mut history = sessions.list_by_iterator(
        "e",
        PageQuery::new().page_token("seed+").page_size(51),
        Some(true),
        &option,
    );
    assert_eq!(
        history
            .next()
            .await
            .unwrap()
            .unwrap()
            .last_message
            .unwrap()
            .status
            .as_deref(),
        Some("future")
    );
    assert_eq!(
        history.next().await.unwrap().unwrap().session_id.as_deref(),
        Some("older")
    );
    assert!(history.next().await.unwrap().is_none());
    let mut turns = coworker
        .session_message
        .list_by_iterator("s", PageQuery::new(), &option)
        .limit(2);
    for id in ["a", "q"] {
        assert_eq!(
            turns.next().await.unwrap().unwrap().message_id.as_deref(),
            Some(id)
        );
    }
    assert!(turns.next().await.unwrap().is_none());
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    for (request, target) in requests.iter().zip([
        "agent_employees/e/sessions",
        "agent_employees/e/sessions?include_last_message=false&page_size=0",
        "agent_employees/e/sessions?include_last_message=true&page_size=51&page_token=seed%2B",
        "agent_employees/e/sessions?include_last_message=true&page_size=51&page_token=a%2B%2F%3D+%26",
        "sessions/s/messages",
        "sessions/s/messages?page_token=b%2B",
    ]) {
        check(request,&format!("GET /open-apis/coworker/v1/{target}"),"tenant",None);
    }
}

#[tokio::test]
async fn resumes_one_live_stream_before_eof() {
    let (addr, server, requests, release) = mock_server_with_gated_chunked_body(
        200,
        "Content-Type: text/event-stream\r\n",
        "id: next\ndata: first\n\n",
        vec!["data: second\n\n"],
    )
    .await;
    let api = client(addr);
    let messages = api.coworker().session_message;
    let mut options = StreamOptions::default();
    options.last_event_id = "opaque+/=".into();
    let mut stream = timeout(Duration::from_secs(3), async {
        let mut stream = messages
            .stream("s/1", "a?#", &options, &tenant())
            .await
            .unwrap();
        assert_eq!(stream.next_event().await.unwrap().unwrap().data, "first");
        assert_eq!(stream.last_event_id(), "next");
        stream
    })
    .await
    .unwrap();
    release.send(()).unwrap();
    assert_eq!(stream.next_event().await.unwrap().unwrap().data, "second");
    assert!(stream.next_event().await.unwrap().is_none());
    server.abort();
    let requests = requests.lock().unwrap();
    check(
        &requests[0],
        "GET /open-apis/coworker/v1/sessions/s%2F1/messages/a%3F%23/stream",
        "tenant",
        None,
    );
    assert!(requests[0].contains("last-event-id: opaque+/="));
    assert!(requests[0].contains("accept: text/event-stream"));
}

#[tokio::test]
async fn invalid_requests_fail_locally_and_text_limit_counts_code_points_and_separators() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let api = client(addr);
    let coworker = api.coworker();
    let messages = coworker.session_message;
    let valid = CreateSessionMessageReqBody::new(vec![
        InputBlock::text("界".repeat(19_998)),
        InputBlock::text(" "),
        InputBlock::text("🙂"),
    ]);
    for body in [
        CreateSessionMessageReqBody::new(vec![]),
        CreateSessionMessageReqBody::new(vec![InputBlock::text(" \n ")]),
        CreateSessionMessageReqBody::new(vec![InputBlock::text("x"); 1001]),
        CreateSessionMessageReqBody::new(vec![
            InputBlock::text("界".repeat(19_999)),
            InputBlock::text("🙂"),
        ]),
        valid.clone().client_token("private鍵"),
    ] {
        assert!(matches!(
            messages.create("s", &body, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let long = CreateAgentEmployeeSessionReqBody::new().client_token("x".repeat(65));
    assert!(
        coworker
            .agent_employee_session
            .create("e", &long, &user())
            .await
            .is_err()
    );
    assert!(messages.get("..", "a", &user()).await.is_err());
    assert!(messages.events("s", " ", &tenant()).await.is_err());
    assert!(
        messages
            .list(
                "s",
                PageQuery::new(),
                &RequestOption {
                    file_download: true,
                    ..user()
                }
            )
            .await
            .is_err()
    );
    let mut headers = http::HeaderMap::new();
    headers.insert("last-event-id", http::HeaderValue::from_static("custom"));
    let option = RequestOption {
        headers: Some(headers),
        ..tenant()
    };
    assert!(
        messages
            .stream("s", "a", &StreamOptions::default(), &option)
            .await
            .is_err()
    );
    assert!(requests.lock().unwrap().is_empty());
    messages.create("s", &valid, &tenant()).await.unwrap();
    assert_eq!(requests.lock().unwrap().len(), 1);
    server.abort();
}

#[tokio::test]
async fn creates_and_streams_are_single_attempt_for_raw_and_typed_requests() {
    for response in [
        http_response(504, "{}"),
        http_response_with_headers(307, "Location: /redirect\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"private"}"#),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![response.clone()]).await;
        let api = client(addr);
        let coworker = api.coworker();
        let session = CreateAgentEmployeeSessionReqBody::new();
        let body = CreateSessionMessageReqBody::new(vec![InputBlock::text("private")]);
        let mut errors = vec![
            coworker
                .agent_employee_session
                .create("e", &session, &user())
                .await
                .unwrap_err(),
            coworker
                .session_message
                .create("s", &body, &user())
                .await
                .unwrap_err(),
            coworker
                .session_message
                .stream("s", "a", &StreamOptions::default(), &user())
                .await
                .unwrap_err(),
        ];
        for (method, path) in [
            (http::Method::POST, "agent_employees/e/sessions"),
            (http::Method::POST, "sessions/s/messages"),
            (http::Method::GET, "sessions/s/messages/a/stream"),
        ] {
            let mut req = ApiReq::new(method, format!("/gateway/open-apis/coworker/v1/{path}"));
            req.supported_access_token_types = vec![AccessTokenType::User];
            errors.push(
                api.raw_request_typed::<serde_json::Value>(&req, &user())
                    .await
                    .unwrap_err(),
            );
        }
        for error in errors {
            if response.contains("99991663") {
                assert!(matches!(&error,LarkError::Api(e) if e.code==99991663));
            }
            assert!(!format!("{error} {error:?}").contains("private"));
        }
        assert_eq!(requests.lock().unwrap().len(), 6);
        server.abort();
    }
}

#[tokio::test]
async fn diagnostics_keep_ids_but_redact_conversations_and_echoed_content() {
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
        r#"{"code":123,"msg":"private-echo"}"#,
    );
    let mut replies = vec![denied; 5];
    replies.push(success(json!({"content_blocks":"private-invalid"})));
    replies.push(http_response(200, r#"{"code":456,"msg":"control"}"#));
    let (addr, server, _) = mock_server_with_requests(replies).await;
    let api = client(addr);
    let coworker = api.coworker();
    let body = CreateSessionMessageReqBody::new(vec![InputBlock::text("private-question")])
        .client_token("private-key");
    let mut options = StreamOptions::default();
    options.last_event_id = "private-event".into();
    let mut raw = ApiReq::new(
        http::Method::GET,
        "/gateway/open-apis/coworker/v1/tmp/%2e%2e/sessions/private-session/messages/private-message/events",
    );
    raw.supported_access_token_types = vec![AccessTokenType::User];
    for error in [
        coworker
            .agent_employee_session
            .list(
                "private-employee",
                PageQuery::new().page_token("private-page"),
                None,
                &user(),
            )
            .await
            .unwrap_err(),
        coworker
            .session_message
            .create("private-session", &body, &user())
            .await
            .unwrap_err(),
        coworker
            .session_message
            .stream("private-session", "private-message", &options, &user())
            .await
            .unwrap_err(),
        coworker
            .session_message
            .list("private-session", PageQuery::new(), &user())
            .await
            .unwrap_err(),
        api.raw_request_typed::<serde_json::Value>(&raw, &user())
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(&error,LarkError::Api(e) if e.code==123));
        assert!(error.to_string().contains("safe-id"));
        assert!(!format!("{error} {error:?} {body:?}").contains("private"));
    }
    let error = coworker
        .session_message
        .get("private-session", "private-id", &tenant())
        .await
        .unwrap_err();
    assert_eq!(error.agent_failure(), Some(&AgentFailure::InvalidData));
    assert!(!format!("{error:?}").contains("private"));
    let mut other = ApiReq::new(
        http::Method::GET,
        "/open-apis/coworker/v1/sessions/s/messages/a/other",
    );
    other.supported_access_token_types = vec![AccessTokenType::User];
    assert!(
        api.raw_request_typed::<serde_json::Value>(&other, &user())
            .await
            .unwrap_err()
            .to_string()
            .contains("control")
    );
    server.abort();
    let logs = String::from_utf8(LOGS.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("/open-apis/coworker/v1/sessions/:session_id/messages"));
    assert!(!logs.contains("private"), "{logs}");
}
