mod common;

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, OnceLock};

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::spark::v1::ListOpenApiKeysQuery;
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, RequestOption};
use serde_json::json;

const RAW_KEY: &str = "synthetic-secret-value-9876";

fn client(addr: std::net::SocketAddr) -> LarkClient {
    integration_logs();
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/gateway"))
        .max_retries(1)
        .log_req_at_debug()
        .build()
        .unwrap()
}

fn user_option() -> RequestOption {
    RequestOption {
        user_access_token: Some("spark-user".into()),
        ..RequestOption::default()
    }
}

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl Write for Logs {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn integration_logs() -> &'static Logs {
    // All tests share tracing's callsite cache. Install one subscriber before
    // any test sends a request so another test cannot register a disabled callsite.
    static LOGS: OnceLock<Logs> = OnceLock::new();
    LOGS.get_or_init(|| {
        let logs = Logs::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_global_default(subscriber).unwrap();
        logs
    })
}

fn check_logs(addr: std::net::SocketAddr, encoded_app_id: &str, response_count: usize) {
    let bytes = integration_logs().0.lock().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let url =
        format!("url=http://{addr}/gateway/open-apis/spark/v1/apps/{encoded_app_id}/oapi_apikeys");
    let responses: Vec<_> = text
        .lines()
        .filter(|line| line.contains("lark.response") && line.contains(&url))
        .collect();
    assert_eq!(responses.len(), response_count, "{responses:?}");
    assert!(
        responses
            .iter()
            .all(|line| line.contains("<omitted sensitive token response>")),
        "{responses:?}"
    );
    assert!(!text.contains(RAW_KEY), "{text}");
}

#[tokio::test]
async fn reads_encode_paths_and_return_only_redacted_key_metadata() {
    let info = json!({
        "api_key_id": "key-id",
        "name": "Orders",
        "status": 1,
        "api_key": RAW_KEY,
        "extra": {"api_key": RAW_KEY},
    });
    let response = json!({"code": 0, "data": {"infos": [
        info.clone(),
        {"api_key_id": "missing", "name": "Missing", "status": 0},
        {"api_key_id": "short", "name": "Short", "status": 2, "api_key": "1234"},
        {"api_key_id": "unknown", "name": "Unknown", "status": 0, "api_key": {"unexpected": RAW_KEY}},
        {"api_key_id": "unicode", "name": "Unicode", "status": 0, "api_key": "前缀甲乙丙丁"}
    ]}});
    let detail = json!({"code": 0, "data": {"info": info}});
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, &response.to_string()),
        http_response(200, &detail.to_string()),
    ])
    .await;

    let client = client(addr);
    let spark = client.spark();
    let list = spark
        .openapi_key
        .list(
            &ListOpenApiKeysQuery::new(" app/:key_id ")
                .limit(12)
                .offset(0),
            &user_option(),
        )
        .await
        .unwrap();
    let detail = spark
        .openapi_key
        .get("app/:key_id", " k/?中文# ", &user_option())
        .await
        .unwrap();

    assert_eq!(list.len(), 5);
    assert_eq!(list[0], detail);
    assert_eq!(detail.api_key_id, "key-id");
    assert_eq!(detail.name, "Orders");
    assert_eq!(detail.status, 1);
    assert_eq!(detail.key_preview, "****9876");
    assert_eq!(list[1].key_preview, "****");
    assert_eq!(list[2].key_preview, "****");
    assert_eq!(list[2].status, 2);
    assert_eq!(list[3].key_preview, "****");
    assert_eq!(list[4].key_preview, "****甲乙丙丁");
    assert!(!format!("{list:?} {detail:?}").contains(RAW_KEY));
    assert_eq!(
        serde_json::to_value(&detail).unwrap(),
        json!({
            "api_key_id": "key-id", "name": "Orders", "status": 1, "key_preview": "****9876",
        })
    );
    check_logs(addr, "app%2F%3Akey_id", 2);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let first_line = requests[0].lines().next().unwrap();
    let mut request_parts = first_line.split_whitespace();
    assert_eq!(request_parts.next(), Some("GET"));
    let request_url = url::Url::parse(&format!(
        "http://localhost{}",
        request_parts.next().unwrap()
    ))
    .unwrap();
    assert_eq!(
        request_url.path(),
        "/gateway/open-apis/spark/v1/apps/app%2F%3Akey_id/oapi_apikeys"
    );
    assert_eq!(
        request_url
            .query_pairs()
            .into_owned()
            .collect::<BTreeMap<_, _>>(),
        BTreeMap::from([("limit".into(), "12".into()), ("offset".into(), "0".into())])
    );
    assert!(requests[1].starts_with(
        "GET /gateway/open-apis/spark/v1/apps/app%2F%3Akey_id/oapi_apikeys/k%2F%3F%E4%B8%AD%E6%96%87%23 "
    ));
    for request in requests.iter() {
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer spark-user\r\n")
        );
    }
    server.abort();
}

#[tokio::test]
async fn requires_a_user_token_and_nonempty_path_segments() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let client = client(addr);
    let spark = client.spark();
    for token in [None, Some(""), Some(" ")] {
        let option = RequestOption {
            tenant_access_token: Some("wrong-token".into()),
            user_access_token: token.map(str::to_owned),
            ..RequestOption::default()
        };
        assert!(matches!(
            spark
                .openapi_key
                .list(&ListOpenApiKeysQuery::new("app_id"), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            spark.openapi_key.get("app_id", "key_id", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for input in ["", " ", ".", ".."] {
        assert!(matches!(
            spark
                .openapi_key
                .list(&ListOpenApiKeysQuery::new(input), &user_option())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            spark.openapi_key.get("app_id", input, &user_option()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn distinguishes_empty_lists_from_missing_details_and_omits_default_paging() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0,"data":{"infos":[]}}"#),
        http_response(200, r#"{"code":0,"data":{"infos":null}}"#),
        http_response(200, r#"{"code":0,"data":{}}"#),
        http_response(200, r#"{"code":0,"data":{}}"#),
    ])
    .await;
    let client = client(addr);
    let spark = client.spark();
    for _ in 0..3 {
        assert!(
            spark
                .openapi_key
                .list(&ListOpenApiKeysQuery::new("app_x"), &user_option())
                .await
                .unwrap()
                .is_empty()
        );
    }
    let error = spark
        .openapi_key
        .get("app_x", "missing", &user_option())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("missing data.info"), "{error}");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for request in &requests[..3] {
        assert!(request.starts_with("GET /gateway/open-apis/spark/v1/apps/app_x/oapi_apikeys "));
    }
    server.abort();
}

#[tokio::test]
async fn errors_keep_diagnostics_without_echoing_secret_in_results_or_logs() {
    let rejection = json!({
        "code": 99991672, "msg": RAW_KEY,
        "error": {"message": RAW_KEY, "details": [{"key": "api_key", "value": RAW_KEY}]},
        "data": {"infos": RAW_KEY},
    });
    let invalid_token = json!({
        "code": 99991671, "msg": RAW_KEY, "error": {"message": RAW_KEY},
    });
    let wrong_type = json!({
        "code": 0, "data": {"info": {"api_key_id": "key-id", "name": "Orders", "status": RAW_KEY}},
    });
    let (addr, server, _) = mock_server_with_requests(vec![
        http_response_with_headers(
            403,
            "Content-Type: application/json\r\nX-Request-Id: rejected-request\r\n",
            &rejection.to_string(),
        ),
        http_response_with_headers(
            401,
            "Content-Type: application/json\r\nX-Tt-Logid: retry-log\r\n",
            &invalid_token.to_string(),
        ),
        http_response_with_headers(
            502,
            "Content-Type: text/plain\r\nX-Tt-Logid: plain-log\r\n",
            RAW_KEY,
        ),
        http_response(200, &wrong_type.to_string()),
    ])
    .await;
    let client = client(addr);
    let spark = client.spark();
    let mut errors = Vec::new();
    let app_id = "app_log_errors";
    errors.push(
        spark
            .openapi_key
            .list(&ListOpenApiKeysQuery::new(app_id), &user_option())
            .await
            .unwrap_err(),
    );
    for _ in 0..3 {
        errors.push(
            spark
                .openapi_key
                .get(app_id, "key-id", &user_option())
                .await
                .unwrap_err(),
        );
    }
    assert!(matches!(&errors[0], LarkError::Api(error)
        if error.code == 99991672
            && error.error.as_ref().and_then(|info| info.log_id.as_deref()) == Some("rejected-request")));
    assert!(matches!(&errors[1], LarkError::Api(error)
        if error.code == 99991671
            && error.error.as_ref().and_then(|info| info.log_id.as_deref()) == Some("retry-log")));
    assert!(errors[2].to_string().contains("HTTP 502"));
    assert!(errors[2].to_string().contains("plain-log"));
    assert!(errors[3].to_string().contains("invalid response data"));
    for error in errors {
        assert!(!format!("{error:?} {error}").contains(RAW_KEY));
    }
    check_logs(addr, app_id, 4);
    server.abort();
}

#[tokio::test]
async fn gateway_status_errors_keep_diagnostics_and_retry_behavior() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(
            429,
            "Content-Type: application/json\r\nX-Request-Id: rate-request\r\n",
            &json!({"code": 42901, "msg": RAW_KEY}).to_string(),
        ),
        http_response_with_headers(
            504,
            "Content-Type: text/plain\r\nX-Tt-Logid: first-timeout\r\n",
            RAW_KEY,
        ),
        http_response_with_headers(
            504,
            "Content-Type: application/json\r\nX-Tt-Logid: last-timeout\r\n",
            &json!({"code": 50401, "msg": RAW_KEY}).to_string(),
        ),
        http_response_with_headers(429, "Request-Id: empty-rate-request\r\n", ""),
    ])
    .await;
    integration_logs();
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/gateway"))
        .max_retries(2)
        .log_req_at_debug()
        .build()
        .unwrap();
    let spark = client.spark();
    let app_id = "app_gateway_status";

    let limited = spark
        .openapi_key
        .list(&ListOpenApiKeysQuery::new(app_id), &user_option())
        .await
        .unwrap_err();
    assert!(
        matches!(&limited, LarkError::RateLimited(message)
        if message.contains("42901") && message.contains("rate-request")),
        "{limited}"
    );
    assert_eq!(requests.lock().unwrap().len(), 1);

    let timeout = spark
        .openapi_key
        .get(app_id, "key-id", &user_option())
        .await
        .unwrap_err();
    assert!(
        matches!(&timeout, LarkError::ServerTimeout(message)
        if message.contains("50401") && message.contains("last-timeout")
            && !message.contains("first-timeout")),
        "{timeout}"
    );
    assert_eq!(requests.lock().unwrap().len(), 3);

    let without_body = spark
        .openapi_key
        .get(app_id, "key-id", &user_option())
        .await
        .unwrap_err();
    assert!(
        matches!(&without_body, LarkError::RateLimited(message)
        if message.contains("empty-rate-request")),
        "{without_body}"
    );
    assert_eq!(requests.lock().unwrap().len(), 4);

    for error in [limited, timeout, without_body] {
        assert!(!format!("{error:?} {error}").contains(RAW_KEY));
    }
    let bytes = integration_logs().0.lock().unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains(RAW_KEY));
    server.abort();
}

#[tokio::test]
async fn raw_key_errors_stay_redacted_when_the_resolver_replaces_the_path() {
    integration_logs();
    let rejection = |status, code| {
        http_response_with_headers(
            status,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            &json!({"code": code, "msg": RAW_KEY, "error": {"message": RAW_KEY, "log_id":"platform-id"}}).to_string(),
        )
    };
    let (addr, _server, requests) = mock_server_with_requests(vec![
        rejection(401, 99991671),
        rejection(403, 99991672),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: invalid-data\r\n",
            &json!({"code":0, "data": RAW_KEY}).to_string(),
        ),
        rejection(429, 42901),
        format!("HTTP/1.1 502 Bad Gateway\r\nX-Request-Id: truncated-id\r\nContent-Length: 1024\r\nConnection: close\r\n\r\n{RAW_KEY}"),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url("https://platform.example")
        .platform_url_resolver(Arc::new(move |_: &str| {
            Ok(format!("http://{addr}/gateway/read"))
        }))
        .log_req_at_debug()
        .build()
        .unwrap();
    let mut req = ApiReq::new(
        http::Method::GET,
        "/open-apis/spark/v1/apps/:app_id/oapi_apikeys",
    );
    req.path_params.set("app_id", "app/a");
    req.supported_access_token_types = vec![AccessTokenType::User];
    let option = user_option();
    let token = client.raw_request(&req, &option).await.unwrap_err();
    let denied = client
        .raw_request_typed::<u64>(&req, &option)
        .await
        .unwrap_err();
    let invalid = client
        .raw_request_typed::<u64>(&req, &option)
        .await
        .unwrap_err();
    let limited = client
        .spark()
        .openapi_key
        .get("app/a", "key", &option)
        .await
        .unwrap_err();
    let truncated = client
        .spark()
        .openapi_key
        .get("app/a", "key", &option)
        .await
        .unwrap_err();
    for error in [&token, &denied, &invalid, &limited, &truncated] {
        assert!(!format!("{error:?} {error}").contains(RAW_KEY));
    }
    for (error, code, id) in [
        (token, 99991671, "platform-id"),
        (denied, 99991672, "safe-id"),
    ] {
        assert!(matches!(error, LarkError::Api(ref api)
            if api.code == code && api.msg == "Spark OpenAPI key request rejected"));
        assert!(error.to_string().contains(id));
    }
    assert!(invalid.to_string().contains("invalid-data"));
    assert!(
        matches!(limited, LarkError::RateLimited(msg) if msg.contains("42901") && msg.contains("safe-id"))
    );
    let requests = requests.lock().unwrap();
    assert!(matches!(truncated, LarkError::Http(_)));
    assert!(truncated.to_string().contains("HTTP 502"));
    assert!(truncated.to_string().contains("truncated-id"));
    assert_eq!(requests.len(), 5);
    assert!(requests.iter().all(|r| r.starts_with("GET /gateway/read ")));
    let logs = integration_logs().0.lock().unwrap();
    assert!(!String::from_utf8_lossy(&logs).contains(RAW_KEY));
}
