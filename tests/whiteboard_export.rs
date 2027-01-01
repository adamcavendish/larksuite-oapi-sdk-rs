mod common;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::service::board::ExportSvgWhiteboardQuery;
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::{Value, json};

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(2)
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
async fn svg_export_encodes_the_id_once_and_returns_decoded_bytes_and_original_json() {
    let svg = "<svg><text>画板</text></svg>\n";
    let encoded = STANDARD.encode(svg);
    let body = json!({"code":0,"data":{"content":encoded,"mime_type":"image/svg+xml"}}).to_string();
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(
            200,
            "X-Tt-Logid: export-id\r\nContent-Type: application/json\r\n",
            &body,
        ),
        success(json!({"content":"PHN2\r\nZy8+"})),
    ])
    .await;
    let sdk = client(addr);
    let board = sdk.board().whiteboard;
    let result = board.export_svg("board/a?b#c %2F", &user()).await.unwrap();
    assert!(result.success());
    assert_eq!(result.data, svg.as_bytes());
    assert_eq!(result.mime_type.as_deref(), Some("image/svg+xml"));
    assert_eq!(result.api_resp.log_id(), Some("export-id"));
    assert_eq!(result.api_resp.raw_body, body.as_bytes());
    assert!(!format!("{result:?}").contains("raw_body"));

    let query = ExportSvgWhiteboardQuery::new("board-2");
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let second = board.export_svg_by_query(&query, &tenant).await.unwrap();
    assert_eq!(second.data, b"<svg/>");
    assert_eq!(second.mime_type, None);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for (request, id, token) in [
        (&requests[0], "board%2Fa%3Fb%23c%20%252F", "user"),
        (&requests[1], "board-2", "tenant"),
    ] {
        check(
            request,
            &format!("POST /open-apis/board/v1/whiteboards/{id}/export"),
            token,
            Some(json!({"export_type":"svg"})),
        );
        assert!(request.contains("content-type: application/json"));
    }
    server.abort();
}

#[tokio::test]
async fn read_only_export_retries_a_gateway_timeout_with_a_managed_tenant_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        http_response(504, ""),
        success(json!({"content":"PHN2Zy8+"})),
    ])
    .await;
    let result = client(addr)
        .board()
        .whiteboard
        .export_svg("wb", &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(result.data, b"<svg/>");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    for request in &requests[1..] {
        check(
            request,
            "POST /open-apis/board/v1/whiteboards/wb/export",
            "managed",
            Some(json!({"export_type":"svg"})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn invalid_ids_credentials_and_download_mode_fail_before_sending() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    let board = sdk.board().whiteboard;
    for id in ["", "  ", ".", ".."] {
        assert!(matches!(
            board.export_svg(id, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    for option in [
        RequestOption::default(),
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            tenant_access_token: Some("".into()),
            ..Default::default()
        },
        RequestOption {
            app_access_token: Some("app".into()),
            ..user()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
        RequestOption {
            headers: Some(headers),
            ..user()
        },
    ] {
        assert!(matches!(
            board.export_svg("wb", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn business_and_http_errors_take_precedence_over_export_content() {
    let rejected = r#"{"code":2345,"msg":"private-message","data":{"content":false}}"#;
    let rejection =
        |status| http_response_with_headers(status, "X-Request-Id: safe-id\r\n", rejected);
    let (addr, server, requests) = mock_server_with_requests(vec![
        rejection(200),
        rejection(404),
        rejection(500),
        http_response(403, "private-body"),
        http_response(502, r#"{"code":0,"data":{"content":"PHN2Zy8+"}}"#),
        http_response_with_headers(429, "X-Tt-Logid: rate-id\r\n", rejected),
    ])
    .await;
    let sdk = client(addr);
    let board = sdk.board().whiteboard;
    let option = user();
    let export = || board.export_svg("private-id", &option);
    for _ in 0..3 {
        let err = export().await.unwrap_err();
        assert!(!format!("{err:?}").contains("private-"));
        let LarkError::Api(error) = err else {
            panic!("expected platform error")
        };
        assert_eq!(error.code, 2345);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    for status in [403, 502] {
        let err = export().await.unwrap_err();
        assert!(matches!(err, LarkError::Transport(_)));
        assert!(err.to_string().contains(&format!("HTTP {status}")));
        assert!(!format!("{err:?}").contains("private-"));
    }
    let err = export().await.unwrap_err();
    assert!(!format!("{err:?}").contains("private-"));
    assert!(
        err.status() == Some(429)
            && err.log_id() == Some("rate-id")
            && err.api_code() == Some(2345)
    );
    assert_eq!(requests.lock().unwrap().len(), 6);
    server.abort();
}

#[tokio::test]
async fn malformed_json_and_missing_empty_or_corrupt_content_never_return_a_file() {
    let bodies = [
        "private-invalid-json",
        r#"{"code":0}"#,
        r#"{"code":0,"data":{}}"#,
        r#"{"code":0,"data":{"content":null}}"#,
        r#"{"code":0,"data":{"content":""}}"#,
        r#"{"code":0,"data":{"content":"\r\n"}}"#,
        r#"{"code":0,"data":{"content":"private-invalid-base64!"}}"#,
        r#"{"code":0,"data":{"content":"PHN2Zy8+","mime_type":["private-type"]}}"#,
    ];
    let responses = bodies
        .iter()
        .map(|body| http_response_with_headers(200, "X-Request-Id: malformed-id\r\n", body))
        .collect();
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let sdk = client(addr);
    for body in bodies {
        let err = sdk
            .board()
            .whiteboard
            .export_svg("private-id", &user())
            .await
            .unwrap_err();
        assert!(
            matches!(
                err,
                LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::InvalidResponse { .. })
                    | LarkError::MissingResponseField { .. }
                    | LarkError::InvalidResponseField { .. }
            ),
            "{body}"
        );
        assert!(err.to_string().contains("malformed-id"), "{body}");
        assert!(!format!("{err:?}").contains("private-"));
    }
    assert_eq!(requests.lock().unwrap().len(), bodies.len());
    server.abort();
}

#[tokio::test]
async fn diagnostics_hide_typed_and_raw_exports_and_leave_other_routes_alone() {
    use std::sync::Mutex;
    use tracing_subscriber::fmt::MakeWriter;
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let content = STANDARD.encode("<svg>private-board</svg>");
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"content":content})),
        http_response(200, r#"{"code":123,"msg":"private-error"}"#),
        http_response(200, r#"{"code":456,"msg":"ordinary error"}"#),
    ])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = user();
    let board = sdk.board().whiteboard;
    board.export_svg("private-id", &option).await.unwrap();
    let mut raw = ApiReq::new(
        http::Method::POST,
        "/open-apis/board/v1/whiteboards/private-path/%2e%2e/open-apis/export/?x=private-query",
    );
    raw.body = Some(ReqBody::json(&json!({"export_type":"private-type"})).unwrap());
    let err = sdk
        .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(!format!("{err:?}").contains("private-"));
    assert!(matches!(err, LarkError::Api(e) if e.code == 123));
    let err = board.get("export", &option).await.unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.code == 456 && e.msg == "ordinary error"));
    let logs = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&logs);
    assert!(logs.contains("/open-apis/board/v1/whiteboards/:whiteboard_id/export"));
    assert_eq!(logs.matches("lark.request method=").count(), 3);
    assert!(!logs.contains("private-"));
    assert!(!logs.contains(&content));
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}
