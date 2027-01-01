use std::sync::Arc;
use std::time::Duration;

use larksuite_oapi_sdk_rs::constants::AccessTokenType;
use larksuite_oapi_sdk_rs::error::LarkError;
use larksuite_oapi_sdk_rs::req::{ApiReq, FormDataField, FormDataValue, ReqBody, RequestOption};
use larksuite_oapi_sdk_rs::service::im::v1::{
    Destination, GetMessageResourceDownloadQuery, OutboundContent, Recipient, SendMessage,
};
use larksuite_oapi_sdk_rs::token::{ClientAssertionProvider, Token};
use larksuite_oapi_sdk_rs::{GoCompatibilityEndpoint, LarkClient};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::time::{advance, pause, resume, timeout};

use crate::common::{
    self, http_response, http_response_with_headers, mock_server, mock_server_with_requests,
};

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("test_app_id", "test_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

#[derive(Debug)]
struct DPoPAssertion;

impl ClientAssertionProvider for DPoPAssertion {
    fn retrieve_token(
        &self,
        _aud: &str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Token, LarkError>> + Send + '_>>
    {
        Box::pin(async {
            Ok(Token {
                value: "assertion".into(),
                target_info: None,
            })
        })
    }
}

// ── Happy path: successful JSON response ──

#[tokio::test]
async fn transport_successful_json_response() {
    let body = r#"{"code":0,"msg":"ok","data":{"id":"123"}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
    let parsed: serde_json::Value = serde_json::from_slice(&resp.raw_body).unwrap();
    assert_eq!(parsed["data"]["id"], "123");
}

#[tokio::test]
async fn buffered_reply_times_out_after_the_first_body_byte() {
    let (addr, _server, requests, _release) = common::mock_server_with_gated_body(
        200,
        "Content-Type: application/json\r\nX-Tt-Logid: reply-log\r\n",
        r#"{"private-body":"#,
        vec![r#"true,"code":0}"#],
    )
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        // The same deadline covers connecting and receiving the log ID.
        // Allow a busy loopback server time to reach the gated body.
        .timeout(Duration::from_secs(2))
        .max_attempts(1)
        .build()
        .unwrap();
    let option = RequestOption {
        tenant_access_token: Some("fixture".into()),
        ..Default::default()
    };
    let body = SendMessage::new(
        Destination::reply(&"om_demo".parse().unwrap()),
        OutboundContent::text("hello"),
    )
    .uuid("01234567-1234-4123-8123-0123456789ab");
    let error = timeout(
        Duration::from_secs(6),
        client.im().message.send(&body, &option),
    )
    .await
    .expect("buffered reply exceeded the outer deadline")
    .unwrap_err();
    assert!(error.is_timeout(), "{error:?}");
    assert_eq!(error.log_id(), Some("reply-log"), "{error:?}");
    assert!(!format!("{error:?} {error}").contains("private-body"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("POST /open-apis/im/v1/messages/om_demo/reply "));
}

async fn stalled_body_after_slow_headers(status: u16) -> LarkError {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        common::read_request(&mut BufReader::new(&mut socket))
            .await
            .unwrap();
        // Spend four seconds of the five-second attempt before sending headers.
        pause();
        advance(Duration::from_secs(4)).await;
        resume();
        let head = format!(
            "HTTP/1.1 {status} Test\r\nX-Request-Id: read-id\r\nContent-Length: 100\r\n\r\n"
        );
        socket.write_all(head.as_bytes()).await.unwrap();
        socket.write_all(b"private-body").await.unwrap();
        std::future::pending::<()>().await;
    });
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .timeout(Duration::from_secs(5))
        .max_attempts(1)
        .build()
        .unwrap();
    let req = ApiReq::new(
        http::Method::GET,
        "/open-apis/agent/v1/sessions/private-id?query=private-query",
    );
    let error = timeout(
        Duration::from_secs(7),
        client.raw_request_with_token(req, AccessTokenType::None, &RequestOption::default()),
    )
    .await
    .expect("body reads must not restart the timeout")
    .unwrap_err();
    server.abort();
    assert!(error.to_string().contains("read-id"));
    assert!(!format!("{error:?} {error}").contains("private-"));
    error
}

#[tokio::test]
async fn buffered_response_uses_only_the_time_left_after_headers() {
    let error = stalled_body_after_slow_headers(200).await;
    assert!(matches!(
        error,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Timeout { .. })
    ));
}

#[tokio::test]
async fn buffered_gateway_diagnostics_preserve_the_status_at_the_attempt_deadline() {
    let error = stalled_body_after_slow_headers(504).await;
    assert!(matches!(
        error,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
    ));
}

#[tokio::test]
async fn download_timeout_covers_buffered_errors_but_leaves_successful_streams_open() {
    for status in [400, 200] {
        let (addr, _server, _requests, release) = common::mock_server_with_gated_body(
            status,
            "Content-Type: application/json\r\n",
            "{",
            vec!["}"],
        )
        .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .timeout(Duration::from_millis(200))
            .disable_token_cache()
            .build()
            .unwrap();
        let message = "message".parse().unwrap();
        let key = "key".parse().unwrap();
        let query = GetMessageResourceDownloadQuery::file(&message, &key);
        let result = timeout(
            Duration::from_secs(2),
            client
                .im()
                .message_resource
                .get_stream_by_query(&query, &common::tenant_option()),
        )
        .await
        .expect("SDK-owned error body exceeded the outer deadline");
        if status == 400 {
            assert!(matches!(
                result,
                Err(LarkError::Transport(
                    larksuite_oapi_sdk_rs::TransportError::Timeout { .. }
                ))
            ));
            continue;
        }
        let mut body = result.unwrap().body;
        assert_eq!(body.next_chunk().await.unwrap().unwrap(), "{");
        pause();
        assert!(
            timeout(Duration::from_secs(1), body.next_chunk())
                .await
                .is_err()
        );
        resume();
        release.send(()).unwrap();
        assert_eq!(body.next_chunk().await.unwrap().unwrap(), "}");
    }
}

// ── Typed request: deserializes data ──

#[tokio::test]
async fn debug_omits_bridge_and_download_payloads_without_consuming_them() {
    let file = http_response_with_headers(
        200,
        "Content-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"private.txt\"\r\n",
        "private-bytes",
    );
    let (addr, _server) = mock_server(vec![
        http_response(200, r#"{"code":0,"data":{"value":"private-data"}}"#),
        file.clone(),
        file,
    ])
    .await;
    let client = client_for(addr);
    let option = common::tenant_option();
    let response = client
        .go_compatibility()
        .request(
            GoCompatibilityEndpoint::PostImV1MessagesSearch,
            [] as [(&str, &str); 0],
            [] as [(&str, &str); 0],
            Some(ReqBody::json(&serde_json::json!({"query":"private-query"})).unwrap()),
            &option,
        )
        .await
        .unwrap();
    let message = "message".parse().unwrap();
    let key = "key".parse().unwrap();
    let query = GetMessageResourceDownloadQuery::file(&message, &key);
    let resource = client.im().message_resource;
    let download = resource.get_by_query(&query, &option).await.unwrap();
    let mut stream = resource.get_stream_by_query(&query, &option).await.unwrap();
    let values: &[&dyn std::fmt::Debug] = &[&response, &download, &stream, &stream.body];
    for value in values {
        for output in [format!("{value:?}"), format!("{value:#?}")] {
            assert!(
                !output.contains("private") && !output.contains("data:"),
                "{output}"
            );
        }
    }
    assert_eq!(
        response.into_data().unwrap().as_value()["value"],
        "private-data"
    );
    assert_eq!(download.file_name.as_deref(), Some("private.txt"));
    assert_eq!(download.data, b"private-bytes");
    assert_eq!(stream.file_name.as_deref(), Some("private.txt"));
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.body.next_chunk().await.unwrap() {
        bytes.extend_from_slice(&chunk);
    }
    assert_eq!(bytes, download.data);
}

#[tokio::test]
async fn transport_typed_request_deserializes() {
    #[derive(serde::Deserialize)]
    struct TestData {
        name: String,
    }

    let body = r#"{"code":0,"msg":"ok","data":{"name":"hello"}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let (_resp, raw) = client
        .raw_request_typed::<TestData>(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert!(!format!("{raw:?}").contains("hello"));
    assert_eq!(raw.data.unwrap().name, "hello");
}

#[tokio::test]
async fn transport_raw_request_typed_reuses_sdk_transport() {
    #[derive(Debug, serde::Deserialize)]
    struct TestData {
        name: String,
    }

    let body = r#"{"code":0,"msg":"ok","data":{"name":"raw"}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/custom");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let (_resp, raw) = client
        .raw_request_typed::<TestData>(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(raw.data.unwrap().name, "raw");
}

#[tokio::test]
async fn transport_raw_request_with_token_sets_supported_token_type() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let api_req = ApiReq::new(http::Method::GET, "/open-apis/custom");
    let option = RequestOption {
        app_access_token: Some("app-token-xyz".to_string()),
        ..Default::default()
    };

    let resp = client
        .raw_request_with_token(api_req, AccessTokenType::App, &option)
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
    let request = requests.lock().unwrap().join("\n").to_ascii_lowercase();
    assert!(request.contains("authorization: bearer app-token-xyz"));
}

#[tokio::test]
async fn transport_dpop_binding_replaces_bearer_and_adds_proof() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;
    let client = client_for(addr);
    let token = "user-token-dpop";
    let key = larksuite_oapi_sdk_rs::DPoPKey::generate();
    let binding = larksuite_oapi_sdk_rs::DPoPBinding::new(token, key).unwrap();
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/custom");
    api_req.supported_access_token_types = vec![AccessTokenType::User];
    let option = RequestOption {
        user_access_token: Some(token.to_string()),
        dpop_binding: Some(binding),
        ..Default::default()
    };

    client.raw_request(&api_req, &option).await.unwrap();
    let request = requests.lock().unwrap().join("\n").to_ascii_lowercase();
    assert!(request.contains("authorization: dpop user-token-dpop"));
    assert!(request.contains("dpop: "));
    assert!(!request.contains("authorization: bearer"));
}

#[tokio::test]
async fn transport_dpop_retry_generates_a_fresh_proof() {
    let first = http_response(504, "gateway timeout");
    let second = http_response(200, r#"{"code":0,"msg":"ok"}"#);
    let (addr, _h, requests) = mock_server_with_requests(vec![first, second]).await;
    let client = LarkClient::builder("test_app_id", "test_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .max_attempts(2)
        .build()
        .unwrap();
    let token = "user-token-retry";
    let binding =
        larksuite_oapi_sdk_rs::DPoPBinding::new(token, larksuite_oapi_sdk_rs::DPoPKey::generate())
            .unwrap();
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/retry");
    api_req.supported_access_token_types = vec![AccessTokenType::User];
    let option = RequestOption {
        user_access_token: Some(token.into()),
        dpop_binding: Some(binding),
        ..Default::default()
    };
    client.raw_request(&api_req, &option).await.unwrap();
    let requests = requests.lock().unwrap();
    let proofs: Vec<_> = requests
        .iter()
        .filter_map(|request| {
            request
                .lines()
                .find(|line| line.to_ascii_lowercase().starts_with("dpop:"))
        })
        .collect();
    assert_eq!(proofs.len(), 2);
    assert_ne!(proofs[0], proofs[1]);
}

#[tokio::test]
async fn transport_client_assertion_restores_dpop_binding_automatically() {
    let token = r#"{"code":0,"access_token":"dpop-token","token_type":"DPoP","expires_in":7200}"#;
    let api = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h, requests) = mock_server_with_requests(vec![
        http_response(200, token),
        http_response(200, api),
        http_response(200, api),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .oauth_base_url(format!("http://{addr}"))
        .client_assertion_provider(std::sync::Arc::new(DPoPAssertion))
        .dpop_mode(larksuite_oapi_sdk_rs::DPoPMode::Preferred)
        .build()
        .unwrap();
    let mut req = ApiReq::new(http::Method::GET, "/open-apis/tenant");
    req.supported_access_token_types = vec![AccessTokenType::Tenant];
    for _ in 0..2 {
        client
            .raw_request(&req, &RequestOption::default())
            .await
            .unwrap();
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in &requests[1..] {
        let request = request.to_ascii_lowercase();
        assert!(request.contains("authorization: dpop dpop-token"));
        assert!(request.contains("dpop: "));
    }
    assert!(
        requests
            .iter()
            .any(|r| r.to_ascii_lowercase().contains("dpop: "))
    );
}

#[tokio::test]
async fn marketplace_client_assertion_requires_manual_token_when_cache_disabled() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"access_token":"isv-token","expires_in":7200,"token_type":"Bearer"}"#,
    )])
    .await;
    let client = LarkClient::builder("app", "")
        .base_url(format!("http://{addr}"))
        .oauth_base_url(format!("http://{addr}"))
        .marketplace()
        .disable_token_cache()
        .client_assertion_provider(Arc::new(DPoPAssertion))
        .build()
        .unwrap();
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];
    let option = RequestOption {
        tenant_key: Some("tenant-a".into()),
        ..Default::default()
    };

    let err = client.raw_request(&api_req, &option).await.unwrap_err();
    assert!(matches!(err, LarkError::IllegalParam(message) if message.field == "access_token"));
    assert!(requests.lock().unwrap().is_empty());

    let option = RequestOption {
        tenant_key: Some("tenant-a".into()),
        tenant_access_token: Some("manual-token".into()),
        ..Default::default()
    };
    assert_eq!(
        client
            .raw_request(&api_req, &option)
            .await
            .unwrap()
            .status_code,
        200
    );
    assert!(
        requests.lock().unwrap()[0]
            .to_ascii_lowercase()
            .contains("authorization: bearer manual-token")
    );
}

#[tokio::test]
async fn marketplace_client_assertion_skips_app_ticket_resend() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"access_token":"isv-token","expires_in":7200,"token_type":"Bearer"}"#,
        ),
        http_response(200, r#"{"code":10012,"msg":"app ticket invalid"}"#),
    ])
    .await;
    let client = LarkClient::builder("app", "")
        .base_url(format!("http://{addr}"))
        .oauth_base_url(format!("http://{addr}"))
        .marketplace()
        .client_assertion_provider(Arc::new(DPoPAssertion))
        .build()
        .unwrap();
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];
    let option = RequestOption {
        tenant_key: Some("tenant-a".into()),
        ..Default::default()
    };

    let response = client.raw_request(&api_req, &option).await.unwrap();
    assert_eq!(response.status_code, 200);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(
        requests
            .iter()
            .all(|request| !request.contains("app_ticket/resend"))
    );
}

#[tokio::test]
async fn transport_rejects_conflicting_dpop_headers() {
    let client = client_for("127.0.0.1:1".parse().unwrap());
    let token = "bound-token";
    let binding =
        larksuite_oapi_sdk_rs::DPoPBinding::new(token, larksuite_oapi_sdk_rs::DPoPKey::generate())
            .unwrap();
    let mut req = ApiReq::new(http::Method::GET, "/open-apis/conflict");
    req.supported_access_token_types = vec![AccessTokenType::User];
    let mut headers = http::HeaderMap::new();
    headers.insert(
        "Authorization",
        http::HeaderValue::from_static("Bearer other"),
    );
    let option = RequestOption {
        user_access_token: Some(token.into()),
        dpop_binding: Some(binding),
        headers: Some(headers),
        ..Default::default()
    };
    let err = client.raw_request(&req, &option).await.unwrap_err();
    assert!(matches!(
        err,
        LarkError::DPoPProof(larksuite_oapi_sdk_rs::DPoPError::HeaderConflict)
    ));
}

#[tokio::test]
async fn transport_raw_request_typed_with_token_sets_supported_token_type() {
    #[derive(Debug, serde::Deserialize)]
    struct TestData {
        name: String,
    }

    let body = r#"{"code":0,"msg":"ok","data":{"name":"raw-token"}}"#;
    let (addr, _h, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let api_req = ApiReq::new(http::Method::GET, "/open-apis/custom");
    let option = RequestOption {
        app_access_token: Some("app-token-xyz".to_string()),
        ..Default::default()
    };

    let (_resp, raw) = client
        .raw_request_typed_with_token::<TestData>(api_req, AccessTokenType::App, &option)
        .await
        .unwrap();
    assert_eq!(raw.data.unwrap().name, "raw-token");
    let request = requests.lock().unwrap().join("\n").to_ascii_lowercase();
    assert!(request.contains("authorization: bearer app-token-xyz"));
}

// ── Typed request: API error code returns Err ──

#[tokio::test]
async fn transport_typed_request_api_error() {
    let body = r#"{"code":10001,"msg":"not found"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let err = client
        .raw_request_typed::<serde_json::Value>(&api_req, &RequestOption::default())
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Api(_)));
}

#[tokio::test]
async fn typed_requests_classify_the_envelope_before_success_data() {
    #[derive(Debug, serde::Deserialize)]
    struct TestData {
        #[serde(rename = "id")]
        _id: String,
    }

    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response_with_headers(
            403,
            "X-Tt-Logid: response-log\r\n",
            r#"{"code":10001,"msg":"denied","data":[{"reason":"policy"}]}"#,
        ),
        http_response_with_headers(502, "Content-Type: text/html\r\n", "<h1>Bad gateway</h1>"),
        http_response(200, r#"{"code":0,"data":{"unexpected":true}}"#),
        http_response(200, r#"{"code":0,"data":null}"#),
    ])
    .await;
    let client = client_for(addr);
    let mut request = ApiReq::new(http::Method::GET, "/open-apis/test");
    request.supported_access_token_types = vec![AccessTokenType::None];
    let option = RequestOption::default();

    let error = client
        .raw_request_typed::<TestData>(&request, &option)
        .await
        .unwrap_err();
    let LarkError::Api(error) = error else {
        panic!("expected platform error, got {error:?}");
    };
    assert_eq!(error.code, 10001);
    assert_eq!(error.msg, "denied");
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("response-log"));
    assert!(matches!(
        client
            .raw_request_typed::<TestData>(&request, &option)
            .await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 502, .. }
        ))
    ));
    assert!(matches!(
        client
            .raw_request_typed::<TestData>(&request, &option)
            .await,
        Err(LarkError::Json(_))
    ));
    let (_, raw) = client
        .raw_request_typed::<TestData>(&request, &option)
        .await
        .unwrap();
    assert!(raw.data.is_none());
    assert_eq!(requests.lock().unwrap().len(), 4);
    handle.abort();
}

#[tokio::test]
async fn transport_typed_request_preserves_rendered_api_error() {
    let body = r#"{"code":3350001,"msg":"invalid param","error":{"message":"Invalid request parameter: request. Invalid reason: insertion is required.","log_id":"log-rendered"}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;
    let client = client_for(addr);
    let mut req = ApiReq::new(http::Method::GET, "/open-apis/test");
    req.supported_access_token_types = vec![AccessTokenType::None];
    let err = client
        .raw_request_typed::<serde_json::Value>(&req, &RequestOption::default())
        .await
        .unwrap_err();
    let LarkError::Api(code_error) = &err else {
        panic!("expected business error, got {err:?}");
    };
    assert_eq!(code_error.code, 3350001);
    assert_eq!(code_error.msg, "invalid param");
    assert_eq!(
        code_error.effective_message(),
        "Invalid request parameter: request. Invalid reason: insertion is required."
    );
    assert_eq!(
        err.to_string(),
        "api error: code: 3350001, msg: Invalid request parameter: request. Invalid reason: insertion is required., log_id: log-rendered"
    );
}

#[tokio::test]
async fn transport_typed_request_ignores_non_string_error_message() {
    let body = r#"{"code":3350001,"msg":"invalid param","error":{"message":{"unexpected":true},"log_id":"log-fallback"}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;
    let client = client_for(addr);
    let mut req = ApiReq::new(http::Method::GET, "/open-apis/test");
    req.supported_access_token_types = vec![AccessTokenType::None];
    let err = client
        .raw_request_typed::<serde_json::Value>(&req, &RequestOption::default())
        .await
        .unwrap_err();
    let LarkError::Api(code_error) = &err else {
        panic!("expected business error, got {err:?}");
    };
    assert_eq!(code_error.code, 3350001);
    assert_eq!(code_error.effective_message(), "invalid param");
    assert_eq!(
        err.to_string(),
        "api error: code: 3350001, msg: invalid param, log_id: log-fallback"
    );
}

#[tokio::test]
async fn transport_typed_request_rendered_message_does_not_fail_success() {
    let body = r#"{"code":0,"msg":"ok","error":{"message":"diagnostic"},"data":{"id":"123"}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;
    let client = client_for(addr);
    let mut req = ApiReq::new(http::Method::GET, "/open-apis/test");
    req.supported_access_token_types = vec![AccessTokenType::None];
    let (resp, raw) = client
        .raw_request_typed::<serde_json::Value>(&req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.raw_body, body.as_bytes());
    assert!(raw.code_error.success());
    assert_eq!(raw.code_error.msg, "ok");
    assert_eq!(raw.code_error.effective_message(), "diagnostic");
    assert_eq!(raw.data.unwrap()["id"], "123");
}

// ── Raw typed file downloads ──

#[tokio::test]
async fn transport_file_download_skips_json_parse() {
    let (addr, _h) = mock_server(vec![
        http_response_with_headers(
            200,
            "Content-Disposition: attachment; filename=\"file.bin\"\r\nContent-Type: application/octet-stream\r\n",
            "binary-data",
        ),
        http_response(403, r#"{"code":9,"msg":"denied"}"#),
    ])
    .await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/download");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let option = RequestOption {
        file_download: true,
        ..Default::default()
    };
    let (resp, raw) = client
        .raw_request_typed::<serde_json::Value>(&api_req, &option)
        .await
        .unwrap();
    assert_eq!(resp.raw_body, b"binary-data");
    assert!(raw.data.is_none());
    assert!(raw.code_error.success());

    let (resp, raw) = client
        .raw_request_typed::<serde_json::Value>(&api_req, &option)
        .await
        .unwrap();
    assert_eq!(resp.check_status().unwrap_err().status(), Some(403));
    assert_eq!(resp.raw_body, br#"{"code":9,"msg":"denied"}"#);
    assert!(raw.data.is_none());
    assert!(raw.code_error.success());
}

#[tokio::test]
async fn raw_file_mode_still_decodes_routes_with_restricted_replay() {
    let (addr, server) = mock_server(vec![http_response(200, r#"{"code":9}"#)]).await;
    let client = client_for(addr);
    let option = RequestOption {
        file_download: true,
        ..common::tenant_option()
    };
    for endpoint in [
        GoCompatibilityEndpoint::GetAilyV1AppStats,
        GoCompatibilityEndpoint::PostContactV3UsersBasicBatch,
    ] {
        let meta = endpoint.meta();
        let req = ApiReq::new(meta.method, meta.path);
        let error = client
            .raw_request_typed_with_token::<u32>(req, AccessTokenType::Tenant, &option)
            .await
            .unwrap_err();
        assert_eq!(error.api_code(), Some(9));
    }
    server.abort();
}

#[tokio::test]
async fn gateway_timeouts_consume_the_first_attempt_and_return_the_last_error() {
    for (limit, count) in [(None, 2), (Some(1), 1), (Some(2), 2), (Some(3), 3)] {
        let (addr, _h, requests) =
            mock_server_with_requests(vec![http_response(504, "gateway timeout")]).await;
        let mut builder = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .disable_token_cache();
        if let Some(limit) = limit {
            builder = builder.max_attempts(limit);
        }
        let client = builder.build().unwrap();
        let req = ApiReq::new(http::Method::GET, "/open-apis/test");
        let result = client.raw_request(&req, &RequestOption::default()).await;
        let error = result.unwrap_err();
        assert_eq!(error.status(), Some(504));
        assert!(error.is_timeout());
        assert_eq!(requests.lock().unwrap().len(), count);
    }
}

#[tokio::test]
async fn rate_limit_response_stops_before_the_next_attempt() {
    let (addr, _h, requests) = mock_server_with_requests(vec![
        "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n".to_string(),
    ])
    .await;

    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .max_attempts(2)
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let err = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(429));
    assert!(err.is_rate_limited());
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn transport_retry_succeeds_after_504() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![
        "HTTP/1.1 504 Gateway Timeout\r\nContent-Length: 0\r\n\r\n".to_string(),
        http_response(200, body),
    ])
    .await;

    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .max_attempts(3)
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

#[tokio::test]
async fn client_assertion_refresh_replaces_the_token_and_its_dpop_binding() {
    use larksuite_oapi_sdk_rs::DPoPMode;

    for (mode, scheme) in [(DPoPMode::Disabled, "Bearer"), (DPoPMode::Required, "DPoP")] {
        let issue = |token| {
            http_response(
                200,
                &serde_json::json!({
                    "code":0, "access_token":token, "token_type":scheme, "expires_in":7200
                })
                .to_string(),
            )
        };
        let ok = http_response(200, r#"{"code":0}"#);
        let (addr, _server, requests) = mock_server_with_requests(vec![
            issue("old"),
            http_response(401, r#"{"code":99991671,"msg":"invalid access token"}"#),
            issue("new"),
            ok.clone(),
            ok,
        ])
        .await;
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .oauth_base_url(format!("http://{addr}"))
            .client_assertion_provider(Arc::new(DPoPAssertion))
            .dpop_mode(mode)
            .build()
            .unwrap();
        let mut req = ApiReq::new(http::Method::GET, "/open-apis/tenant");
        req.supported_access_token_types = vec![AccessTokenType::Tenant];
        for _ in 0..2 {
            client
                .raw_request(&req, &RequestOption::default())
                .await
                .unwrap();
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        for index in [0, 2] {
            assert!(requests[index].starts_with("POST /oauth/v3/token "));
        }
        for (index, token) in [(1, "old"), (3, "new"), (4, "new")] {
            assert!(requests[index].contains(&format!("authorization: {scheme} {token}\r\n")));
        }
        if mode == DPoPMode::Required {
            let proofs: std::collections::HashSet<_> = requests
                .iter()
                .map(|request| {
                    request
                        .lines()
                        .find(|line| line.starts_with("dpop: "))
                        .unwrap()
                })
                .collect();
            assert_eq!(proofs.len(), 5);
        }
    }
}

// ── Custom request ID is sent ──

#[tokio::test]
async fn transport_custom_request_id() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let option = RequestOption {
        request_id: Some("custom-req-id-123".to_string()),
        ..Default::default()
    };
    let resp = client.raw_request(&api_req, &option).await.unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── Bearer token passed for user access token ──

#[tokio::test]
async fn transport_bearer_token_user() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::User];

    let option = RequestOption {
        user_access_token: Some("u-token-abc".to_string()),
        ..Default::default()
    };
    let resp = client.raw_request(&api_req, &option).await.unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── Bearer token passed for app access token ──

#[tokio::test]
async fn transport_bearer_token_app() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::App];

    let option = RequestOption {
        app_access_token: Some("app-token-xyz".to_string()),
        ..Default::default()
    };
    let resp = client.raw_request(&api_req, &option).await.unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── POST with JSON body ──

#[tokio::test]
async fn transport_post_json_body() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let option = RequestOption::default();
    let mut api_req = ApiReq::new(http::Method::POST, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];
    api_req.body = Some(ReqBody::Json(serde_json::json!({"key": "value"}).into()));

    let resp = client.raw_request(&api_req, &option).await.unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── PUT with JSON body ──

#[tokio::test]
async fn transport_put_json_body() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::PUT, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];
    api_req.body = Some(ReqBody::Json(serde_json::json!({"updated": true}).into()));
    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── PATCH with JSON body ──

#[tokio::test]
async fn transport_patch_json_body() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::PATCH, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];
    api_req.body = Some(ReqBody::Json(serde_json::json!({"patched": true}).into()));
    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── DELETE ──

#[tokio::test]
async fn transport_delete() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::DELETE, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];
    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── Helpdesk auth header ──

#[tokio::test]
async fn transport_helpdesk_auth() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .helpdesk_credential("hd_id", "hd_token")
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/helpdesk/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let option = RequestOption {
        need_helpdesk_auth: true,
        ..Default::default()
    };
    let resp = client.raw_request(&api_req, &option).await.unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── Default headers are sent ──

#[tokio::test]
async fn transport_default_headers() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let mut headers = http::HeaderMap::new();
    headers.insert("X-Custom-Header", "custom-value".parse().unwrap());

    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .default_headers(headers)
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── Per-request headers ──

#[tokio::test]
async fn transport_per_request_headers() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let mut req_headers = http::HeaderMap::new();
    req_headers.insert("X-Per-Request", "per-value".parse().unwrap());

    let option = RequestOption {
        headers: Some(req_headers),
        ..Default::default()
    };
    let resp = client.raw_request(&api_req, &option).await.unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── Non-JSON content type: token error not detected ──

#[tokio::test]
async fn transport_non_json_response_not_parsed_as_error() {
    let (addr, _h) = mock_server(vec![http_response_with_headers(
        200,
        "Content-Type: text/plain\r\n",
        "not json at all",
    )])
    .await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
    assert_eq!(
        std::str::from_utf8(&resp.raw_body).unwrap(),
        "not json at all"
    );
}

// ── Self-built app token fetch ──

#[tokio::test]
async fn transport_self_built_token_fetch() {
    let token_resp = r#"{"code":0,"msg":"ok","app_access_token":"fetched_token","expire":7200}"#;
    let api_resp = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _h) = mock_server(vec![
        http_response(200, token_resp),
        http_response(200, api_resp),
    ])
    .await;

    let client = LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::App];

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── Self-built tenant token fetch ──

#[tokio::test]
async fn transport_self_built_tenant_token_fetch() {
    let token_resp = r#"{"code":0,"msg":"ok","tenant_access_token":"tenant_tok","expire":7200}"#;
    let api_resp = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![
        http_response(200, token_resp),
        http_response(200, api_resp),
    ])
    .await;

    let client = LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── validate_token_type: user token on tenant-only API ──

#[tokio::test]
async fn transport_rejects_user_token_on_tenant_only_api() {
    let client = LarkClient::builder("app", "secret")
        .disable_token_cache()
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];

    let option = RequestOption {
        user_access_token: Some("user-tok".to_string()),
        ..Default::default()
    };
    let err = client.raw_request(&api_req, &option).await.unwrap_err();
    assert!(matches!(err, LarkError::IllegalParam(_)));
}

// ── validate_token_type: app token on user-only API ──

#[tokio::test]
async fn transport_rejects_app_token_on_user_only_api() {
    let client = LarkClient::builder("app", "secret")
        .disable_token_cache()
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::User];

    let option = RequestOption {
        app_access_token: Some("app-tok".to_string()),
        ..Default::default()
    };
    let err = client.raw_request(&api_req, &option).await.unwrap_err();
    assert!(matches!(err, LarkError::IllegalParam(_)));
}

// ── validate_token_type: tenant token on app-only API ──

#[tokio::test]
async fn transport_rejects_tenant_token_on_app_only_api() {
    let client = LarkClient::builder("app", "secret")
        .disable_token_cache()
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::App];

    let option = RequestOption {
        tenant_access_token: Some("tenant-tok".to_string()),
        ..Default::default()
    };
    let err = client.raw_request(&api_req, &option).await.unwrap_err();
    assert!(matches!(err, LarkError::IllegalParam(_)));
}

// ── AccessTokenType::None skips validation ──

#[tokio::test]
async fn transport_none_token_type_skips_validation() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let option = RequestOption {
        user_access_token: Some("u-tok".to_string()),
        app_access_token: Some("a-tok".to_string()),
        ..Default::default()
    };
    let resp = client.raw_request(&api_req, &option).await.unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── FormData multipart upload ──

#[tokio::test]
async fn transport_formdata_text_field() {
    let body = r#"{"code":0,"msg":"ok","data":{"file_key":"fk_123"}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::POST, "/open-apis/drive/v1/files/upload_all");
    api_req.supported_access_token_types = vec![AccessTokenType::None];
    api_req.body = Some(ReqBody::FormData(vec![FormDataField {
        name: "file_name".to_string(),
        value: FormDataValue::Text("test.txt".to_string()),
    }]));

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

#[tokio::test]
async fn transport_formdata_file_upload() {
    let body = r#"{"code":0,"msg":"ok","data":{"file_key":"fk_456"}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::POST, "/open-apis/drive/v1/files/upload_all");
    api_req.supported_access_token_types = vec![AccessTokenType::None];
    api_req.body = Some(ReqBody::FormData(vec![
        FormDataField {
            name: "file_name".to_string(),
            value: FormDataValue::Text("report.pdf".to_string()),
        },
        FormDataField {
            name: "file".to_string(),
            value: FormDataValue::File {
                filename: "report.pdf".to_string(),
                data: b"PDF_CONTENT".to_vec().into(),
                content_type: Some("application/pdf".to_string()),
            },
        },
    ]));

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

#[tokio::test]
async fn transport_formdata_file_no_content_type() {
    let body = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::POST, "/open-apis/im/v1/images");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];
    api_req.body = Some(ReqBody::FormData(vec![FormDataField {
        name: "image".to_string(),
        value: FormDataValue::File {
            filename: "photo.png".to_string(),
            data: vec![0x89, 0x50, 0x4E, 0x47].into(),
            content_type: None,
        },
    }]));

    let resp = client
        .raw_request(&api_req, &common::tenant_option())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── App ticket invalid triggers apply_app_ticket ──

#[tokio::test]
async fn transport_app_ticket_invalid_triggers_retry() {
    let ticket_invalid_resp = r#"{"code":10012,"msg":"app ticket invalid"}"#;
    let success_resp = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _h) = mock_server(vec![
        http_response(200, ticket_invalid_resp),
        http_response(200, success_resp),
    ])
    .await;

    let client = client_for(addr);
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── Requests with token cache enabled and app token supported ──

#[tokio::test]
async fn transport_cache_enabled_app_token_type() {
    let token_resp = r#"{"code":0,"msg":"ok","app_access_token":"auto_app_tok","expire":7200}"#;
    let api_resp = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _h) = mock_server(vec![
        http_response(200, token_resp),
        http_response(200, api_resp),
    ])
    .await;

    let client = LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::App];

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── Requests with user token takes priority over tenant ──

#[tokio::test]
async fn transport_user_token_priority_over_tenant() {
    let body = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant, AccessTokenType::User];

    let option = RequestOption {
        user_access_token: Some("user_tok".to_string()),
        ..Default::default()
    };
    let resp = client.raw_request(&api_req, &option).await.unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── empty supported_access_token_types treated as None ──

#[tokio::test]
async fn transport_empty_supported_tokens_treated_as_none() {
    let body = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();

    let api_req = ApiReq::new(http::Method::GET, "/open-apis/test");

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

// ── log_level filtering disables debug logging ──

#[tokio::test]
async fn transport_log_level_filters_debug() {
    let body = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .log_level(tracing::Level::ERROR)
        .build()
        .unwrap();

    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/test");
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let resp = client
        .raw_request(&api_req, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(resp.status_code, 200);
}

#[tokio::test]
async fn explicit_tokens_override_automatic_credentials_even_with_a_warm_cache() {
    for kind in [AccessTokenType::App, AccessTokenType::Tenant] {
        let issued = match kind {
            AccessTokenType::App => r#"{"code":0,"app_access_token":"issued","expire":7200}"#,
            _ => r#"{"code":0,"tenant_access_token":"issued","expire":7200}"#,
        };
        let ok = http_response(200, r#"{"code":0}"#);
        let (addr, handle, requests) = mock_server_with_requests(vec![
            ok.clone(),
            http_response(200, issued),
            ok.clone(),
            ok.clone(),
            ok,
        ])
        .await;
        let client = LarkClient::builder("test_app", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let mut req = ApiReq::new(http::Method::GET, "/open-apis/resource");
        req.supported_access_token_types = vec![kind];
        let mut explicit = RequestOption::default();
        if kind == AccessTokenType::App {
            explicit.app_access_token = Some("manual".into());
        } else {
            explicit.tenant_access_token = Some("manual".into());
        }
        let automatic = RequestOption::default();
        for option in [&explicit, &automatic, &explicit, &automatic] {
            client.raw_request(&req, option).await.unwrap();
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        assert!(requests[1].starts_with("POST /open-apis/auth/v3/"));
        for (index, token) in [(0, "manual"), (2, "issued"), (3, "manual"), (4, "issued")] {
            assert!(requests[index].starts_with("GET /open-apis/resource "));
            assert!(
                requests[index]
                    .to_ascii_lowercase()
                    .contains(&format!("authorization: bearer {token}\r\n"))
            );
        }
        handle.abort();
    }
}

#[tokio::test]
async fn typed_streaming_and_single_send_use_the_selected_identity() {
    for cache in [true, false] {
        let (addr, handle, requests) = mock_server_with_requests(vec![http_response(
            200,
            r#"{"code":0,"data":{"message_id":"om_ok"}}"#,
        )])
        .await;
        let builder = LarkClient::builder("app", "secret").base_url(format!("http://{addr}"));
        let client = if cache {
            builder
        } else {
            builder.disable_token_cache()
        }
        .build()
        .unwrap();
        let mut option = RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..Default::default()
        };
        client
            .im()
            .message
            .send(
                &SendMessage::new(
                    Destination::Create(Recipient::Chat("oc_chat".parse().unwrap())),
                    OutboundContent::text("hello"),
                ),
                &option,
            )
            .await
            .unwrap();
        client
            .im()
            .message_resource
            .get_stream_by_query(
                &GetMessageResourceDownloadQuery::image(
                    &"m".parse().unwrap(),
                    &"k".parse().unwrap(),
                ),
                &option,
            )
            .await
            .unwrap();
        option.user_access_token = Some("user".into());
        client
            .vc()
            .bot
            .countdown(serde_json::json!({"action":"close_window"}), &option)
            .await
            .unwrap();
        let mut req = ApiReq::new(http::Method::GET, "/open-apis/resource");
        req.supported_access_token_types = vec![AccessTokenType::Tenant, AccessTokenType::App];
        option.user_access_token = None;
        option.app_access_token = Some("app".into());
        client.raw_request(&req, &option).await.unwrap();
        option.tenant_access_token = None;
        client.raw_request(&req, &option).await.unwrap();
        req.supported_access_token_types = vec![AccessTokenType::None];
        client.raw_request(&req, &option).await.unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 6);
        for (request, expected) in requests
            .iter()
            .zip(["tenant", "tenant", "user", "tenant", "app"])
        {
            assert!(
                request
                    .to_ascii_lowercase()
                    .contains(&format!("authorization: bearer {expected}\r\n"))
            );
        }
        assert!(!requests[5].to_ascii_lowercase().contains("authorization:"));
        handle.abort();
    }
}
