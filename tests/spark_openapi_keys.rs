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
        .max_attempts(1)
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

fn check_logs(addr: std::net::SocketAddr, response_count: usize) {
    let bytes = integration_logs().0.lock().unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let url = format!("url=http://{addr}/open-apis/spark/v1/apps/:app_id/oapi_apikeys");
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
    check_logs(addr, 2);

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
    assert!(
        matches!(
            error,
            LarkError::MissingResponseField {
                field: "data.info",
                ..
            }
        ),
        "{error}"
    );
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
    check_logs(addr, 4);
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
        .max_attempts(2)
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
        limited.status() == Some(429)
            && limited.api_code() == Some(42901)
            && limited.log_id() == Some("rate-request"),
        "{limited}"
    );
    assert_eq!(requests.lock().unwrap().len(), 1);

    let timeout = spark
        .openapi_key
        .get(app_id, "key-id", &user_option())
        .await
        .unwrap_err();
    assert!(
        timeout.status() == Some(504)
            && timeout.api_code() == Some(50401)
            && timeout.log_id() == Some("last-timeout")
            && timeout.log_id() != Some("first-timeout"),
        "{timeout}"
    );
    assert_eq!(requests.lock().unwrap().len(), 3);

    let without_body = spark
        .openapi_key
        .get(app_id, "key-id", &user_option())
        .await
        .unwrap_err();
    assert!(
        without_body.status() == Some(429) && without_body.log_id() == Some("empty-rate-request"),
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
        limited.status() == Some(429)
            && limited.api_code() == Some(42901)
            && limited.log_id() == Some("safe-id")
    );
    let requests = requests.lock().unwrap();
    assert!(matches!(truncated, LarkError::Transport(_)));
    assert!(truncated.to_string().contains("HTTP 502"));
    assert!(truncated.to_string().contains("truncated-id"));
    assert_eq!(requests.len(), 5);
    assert!(requests.iter().all(|r| r.starts_with("GET /gateway/read ")));
    let logs = integration_logs().0.lock().unwrap();
    assert!(!String::from_utf8_lossy(&logs).contains(RAW_KEY));
}

mod writes {
    use crate::common::{
        check, http_response, http_response_with_headers, mock_server_with_requests, success,
    };
    use larksuite_oapi_sdk_rs::service::spark::{
        CreateOpenApiKeyRequest, ListOpenApiKeysQuery, OpenApiKeyRoute, OpenApiKeyScope,
        UpdateOpenApiKeyRequest,
    };
    use larksuite_oapi_sdk_rs::{
        AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
    };
    use serde_json::json;

    use super::{RAW_KEY, check_logs, client, integration_logs, user_option};

    const USER: &str = "spark-user";
    const CREATE: &str =
        "POST /gateway/open-apis/spark/v1/apps/private-app%2F%25%E4%B8%AD/oapi_apikeys";
    const PATCH: &str = "PATCH /gateway/open-apis/spark/v1/apps/private-app%2F%25%E4%B8%AD/oapi_apikeys/private-key%2F%25%E4%B8%AD";
    const APP: &str = " private-app/%中 ";
    const KEY: &str = " private-key/%中 ";

    #[tokio::test]
    async fn issuance_exposes_the_secret_only_through_the_explicit_accessor() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"api_key_id":"id1","info":{"api_key":RAW_KEY,"name":"private-name","status":1}})),
            success(json!({"info":{"api_key_id":"id2","api_key":RAW_KEY}})),
            success(json!({"api_key":RAW_KEY,"info":{"api_key_id":"id3"}})),
            success(json!({"api_key":RAW_KEY})),
        ]).await;
        let sdk = client(addr);
        let keys = sdk.spark().openapi_key;
        let option = user_option();
        let routes = [
            OpenApiKeyRoute::new("GET", "/openapi/orders").unwrap(),
            OpenApiKeyRoute::new("PATCH", "/openapi/orders/{id}").unwrap(),
        ];
        let restricted = CreateOpenApiKeyRequest::new(APP, " private-name ")
            .scope(OpenApiKeyScope::routes(&routes))
            .allow_preview(false);
        let simple = CreateOpenApiKeyRequest::new(APP, "basic");
        for (key, id) in [
            (keys.create(&restricted, &option).await.unwrap(), "id1"),
            (keys.create(&simple, &option).await.unwrap(), "id2"),
            (keys.reset(APP, KEY, &option).await.unwrap(), "id3"),
            (keys.reset(APP, KEY, &option).await.unwrap(), KEY.trim()),
        ] {
            assert_eq!(key.api_key_id, id);
            assert_eq!(key.api_key(), RAW_KEY);
            assert!(!format!("{key:?}").contains(RAW_KEY));
            assert_eq!(json!(key), json!({"api_key_id":id}));
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        check(
            &requests[0],
            CREATE,
            USER,
            Some(json!({
                "name":"private-name",
                "config":{"is_allow_access_preview":false,"request_scope":{
                    "allow_all":false,"http_infos":[
                        {"http_method":"GET","http_path":"/openapi/orders"},
                        {"http_method":"PATCH","http_path":"/openapi/orders/{id}"}
                    ]
                }}
            })),
        );
        check(&requests[1], CREATE, USER, Some(json!({"name":"basic"})));
        for req in &requests[2..] {
            check(
                req,
                "POST /gateway/open-apis/spark/v1/apps/private-app%2F%25%E4%B8%AD/oapi_apikeys/private-key%2F%25%E4%B8%AD/refresh",
                USER,
                None,
            );
        }
        check_logs(addr, 4);
        let logs = integration_logs().0.lock().unwrap();
        let text = String::from_utf8_lossy(&logs);
        assert!(!text.contains("private-"));
        assert!(text.contains("/oapi_apikeys/:key_id/refresh"));
        server.abort();
    }

    #[tokio::test]
    async fn partial_updates_and_status_changes_return_masked_metadata_and_delete_has_no_body() {
        let metadata = success(json!({"info":{
            "api_key_id":"k", "name":"orders", "status":1, "api_key":RAW_KEY,
            "unknown":{"api_key":RAW_KEY}
        }}));
        let mut responses = vec![metadata; 5];
        responses.push(success(
            json!({"info":{"api_key_id":"k","name":"orders","status":0,"api_key":RAW_KEY}}),
        ));
        responses.push(success(json!({})));
        let (addr, server, requests) = mock_server_with_requests(responses).await;
        let sdk = client(addr);
        let keys = sdk.spark().openapi_key;
        let option = user_option();
        let update = || UpdateOpenApiKeyRequest::new(APP, KEY);
        let updates = [
            update().name(" orders "),
            update().allow_preview(false),
            update().scope(OpenApiKeyScope::all()).allow_preview(true),
            update().scope(OpenApiKeyScope::routes(&[])),
        ];
        let mut results = Vec::new();
        for request in updates {
            results.push(keys.update(&request, &option).await.unwrap());
        }
        results.push(keys.enable(APP, KEY, &option).await.unwrap());
        results.push(keys.disable(APP, KEY, &option).await.unwrap());
        assert_eq!(results[4].status, 1);
        assert_eq!(results[5].status, 0);
        for info in results {
            assert_eq!(info.key_preview, "****9876");
            assert!(!format!("{info:?}").contains(RAW_KEY));
            assert_eq!(
                json!(info),
                json!({"api_key_id":"k","name":"orders","status":info.status,"key_preview":"****9876"})
            );
        }
        keys.delete(APP, KEY, &option).await.unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 7);
        for (req, body) in requests.iter().zip([
            json!({"name":"orders"}),
            json!({"config":{"is_allow_access_preview":false}}),
            json!({"config":{"request_scope":{"allow_all":true},"is_allow_access_preview":true}}),
            json!({"config":{"request_scope":{"allow_all":false,"http_infos":[]}}}),
            json!({"status":1}),
            json!({"status":0}),
        ]) {
            check(req, PATCH, USER, Some(body));
        }
        check(
            &requests[6],
            "DELETE /gateway/open-apis/spark/v1/apps/private-app%2F%25%E4%B8%AD/oapi_apikeys/private-key%2F%25%E4%B8%AD",
            USER,
            None,
        );
        check_logs(addr, 7);
        server.abort();
    }

    #[tokio::test]
    async fn invalid_names_routes_ids_and_empty_updates_fail_before_io() {
        let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
        let sdk = client(addr);
        let keys = sdk.spark().openapi_key;
        let opt = user_option();
        for method in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
            assert!(OpenApiKeyRoute::new(method, "/openapi/x").is_ok());
        }
        for method in ["", "get", "TRACE", "HEAD", "OPTIONS", "CONNECT"] {
            assert!(OpenApiKeyRoute::new(method, "/openapi/x").is_err());
        }
        for path in [
            "",
            "openapi/x",
            "/other",
            "/openapi//x",
            "/openapi/../private-x",
            "/openapi/a b",
        ] {
            assert!(OpenApiKeyRoute::new("GET", path).is_err());
        }
        for id in ["", " ", ".", ".."] {
            assert!(matches!(
                keys.create(&CreateOpenApiKeyRequest::new(id, "a"), &opt)
                    .await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                keys.delete(APP, id, &opt).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                keys.reset(id, KEY, &opt).await,
                Err(LarkError::IllegalParam(_))
            ));
            assert!(matches!(
                keys.enable(APP, id, &opt).await,
                Err(LarkError::IllegalParam(_))
            ));
        }
        assert!(
            keys.create(&CreateOpenApiKeyRequest::new(APP, "  "), &opt)
                .await
                .is_err()
        );
        assert!(
            keys.update(&UpdateOpenApiKeyRequest::new(APP, KEY), &opt)
                .await
                .is_err()
        );
        assert!(
            keys.update(
                &UpdateOpenApiKeyRequest::new(APP, KEY)
                    .name(" ")
                    .allow_preview(false),
                &opt
            )
            .await
            .is_err()
        );
        assert!(requests.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn every_key_method_requires_user_json_without_authorization_overrides() {
        let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
        let sdk = client(addr);
        let mut headers = http::HeaderMap::new();
        headers.insert("Authorization", "Bearer override".parse().unwrap());
        let overridden = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .default_headers(headers.clone())
            .build()
            .unwrap();
        for (sdk, opt) in [
            (&sdk, RequestOption::default()),
            (
                &sdk,
                RequestOption {
                    tenant_access_token: Some("tenant".into()),
                    ..Default::default()
                },
            ),
            (
                &sdk,
                RequestOption {
                    user_access_token: Some(" ".into()),
                    ..user_option()
                },
            ),
            (
                &sdk,
                RequestOption {
                    file_download: true,
                    ..user_option()
                },
            ),
            (
                &sdk,
                RequestOption {
                    headers: Some(headers),
                    ..user_option()
                },
            ),
            (&overridden, user_option()),
        ] {
            let keys = sdk.spark().openapi_key;
            for error in [
                keys.list(&ListOpenApiKeysQuery::new(APP), &opt)
                    .await
                    .unwrap_err(),
                keys.get(APP, KEY, &opt).await.unwrap_err(),
                keys.create(&CreateOpenApiKeyRequest::new(APP, "name"), &opt)
                    .await
                    .unwrap_err(),
                keys.update(&UpdateOpenApiKeyRequest::new(APP, KEY).name("name"), &opt)
                    .await
                    .unwrap_err(),
                keys.enable(APP, KEY, &opt).await.unwrap_err(),
                keys.disable(APP, KEY, &opt).await.unwrap_err(),
                keys.reset(APP, KEY, &opt).await.unwrap_err(),
                keys.delete(APP, KEY, &opt).await.unwrap_err(),
            ] {
                assert!(matches!(error, LarkError::IllegalParam(_)));
            }
        }
        assert!(requests.lock().unwrap().is_empty());
        server.abort();
    }

    #[tokio::test]
    async fn issuance_rejects_missing_or_invalid_credentials_without_echoing_data() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            success(json!({"api_key":RAW_KEY})),
            success(json!({"api_key_id":"k","info":{"api_key":" "}})),
            success(json!({"info":{"api_key":{"bad":RAW_KEY}}})),
            success(json!({"api_key_id":"k"})),
            success(json!({"api_key":RAW_KEY})),
        ])
        .await;
        let sdk = client(addr);
        let keys = sdk.spark().openapi_key;
        let opt = user_option();
        let issue = CreateOpenApiKeyRequest::new(APP, "name");
        for error in [
            keys.create(&issue, &opt).await.unwrap_err(),
            keys.create(&issue, &opt).await.unwrap_err(),
            keys.reset(APP, KEY, &opt).await.unwrap_err(),
            keys.reset(APP, KEY, &opt).await.unwrap_err(),
            keys.disable(APP, KEY, &opt).await.unwrap_err(),
        ] {
            assert!(matches!(
                error,
                LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::InvalidResponse { .. })
                    | LarkError::MissingResponseField { .. }
                    | LarkError::InvalidResponseField { .. }
            ));
            assert!(!format!("{error:?} {error}").contains(RAW_KEY));
        }
        assert_eq!(requests.lock().unwrap().len(), 5);
        check_logs(addr, 5);
        server.abort();
    }

    #[tokio::test]
    async fn writes_never_replay_or_echo_rejected_credentials() {
        let failures = [
            http_response_with_headers(
                504,
                "X-Request-Id: safe-timeout\r\n",
                &json!({"code":50401,"msg":RAW_KEY}).to_string(),
            ),
            http_response_with_headers(307, "Location: /redirected\r\n", ""),
            http_response(
                200,
                &json!({"code":99991663,"msg":RAW_KEY,"error":{"log_id":"safe-id"}}).to_string(),
            ),
        ];
        let (addr, server, requests) =
            mock_server_with_requests(failures.into_iter().cycle().take(18).collect()).await;
        integration_logs();
        let sdk = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}/gateway"))
            .max_attempts(2)
            .log_req_at_debug()
            .build()
            .unwrap();
        let keys = sdk.spark().openapi_key;
        let opt = user_option();
        let create = CreateOpenApiKeyRequest::new(APP, "private-name");
        let update = UpdateOpenApiKeyRequest::new(APP, KEY).name("private-name");
        for operation in 0..6 {
            for failure in 0..3 {
                let error = match operation {
                    0 => keys.create(&create, &opt).await.unwrap_err(),
                    1 => keys.reset(APP, KEY, &opt).await.unwrap_err(),
                    2 => keys.update(&update, &opt).await.unwrap_err(),
                    3 => keys.enable(APP, KEY, &opt).await.unwrap_err(),
                    4 => keys.disable(APP, KEY, &opt).await.unwrap_err(),
                    _ => keys.delete(APP, KEY, &opt).await.unwrap_err(),
                };
                assert_eq!(requests.lock().unwrap().len(), operation * 3 + failure + 1);
                let text = format!("{error:?} {error}");
                assert!(!text.contains(RAW_KEY) && !text.contains("private-"));
                match failure {
                    0 => assert!(
                        error.status() == Some(504)
                            && error.log_id() == Some("safe-timeout")
                            && error.api_code() == Some(50401)
                    ),
                    1 => assert!(matches!(
                        error,
                        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                            status: 307,
                            ..
                        })
                    )),
                    _ => {
                        let LarkError::Api(e) = error else {
                            panic!("expected token rejection")
                        };
                        assert_eq!(e.code, 99991663);
                        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
                    }
                }
            }
        }
        server.abort();
    }

    #[tokio::test]
    async fn raw_key_routes_redact_identifiers_body_and_errors_but_leave_neighbors_alone() {
        let rejection = http_response(
            200,
            &json!({"code":40301,"msg":RAW_KEY,"error":{"log_id":"safe-id"}}).to_string(),
        );
        let mut responses = vec![rejection; 4];
        responses.push(http_response(200, r#"{"code":42,"msg":"ordinary error"}"#));
        let (addr, server, requests) = mock_server_with_requests(responses).await;
        let sdk = client(addr);
        for (method, route) in [
            (http::Method::POST, "private-app/./oapi_apikeys"),
            (http::Method::PATCH, "private-app/oapi_apikeys/private-id"),
            (http::Method::DELETE, "private-app/oapi_apikeys/private-id/"),
            (
                http::Method::POST,
                "private-app/oapi_apikeys/open-apis/extra/%2e%2e/refresh",
            ),
        ] {
            let mut req = ApiReq::new(method, format!("/open-apis/spark/v1/apps/{route}"));
            if req.http_method == http::Method::PATCH {
                req.body = Some(ReqBody::json(&json!({"name":"private-name"})).unwrap());
            }
            let error = sdk
                .raw_request_typed_with_token::<serde_json::Value>(
                    req,
                    AccessTokenType::User,
                    &user_option(),
                )
                .await
                .unwrap_err();
            assert!(!format!("{error:?} {error}").contains(RAW_KEY));
            let LarkError::Api(e) = error else {
                panic!("expected rejection")
            };
            assert_eq!(e.code, 40301);
            assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
        }
        let neighbor = ApiReq::new(
            http::Method::POST,
            "/open-apis/spark/v1/apps/neighbor/oapi_apikeys_history",
        );
        let error = sdk
            .raw_request_typed_with_token::<serde_json::Value>(
                neighbor,
                AccessTokenType::User,
                &user_option(),
            )
            .await
            .unwrap_err();
        assert!(matches!(error,LarkError::Api(e) if e.msg == "ordinary error"));
        assert_eq!(requests.lock().unwrap().len(), 5);
        let logs = integration_logs().0.lock().unwrap();
        let text = String::from_utf8_lossy(&logs);
        assert!(text.contains("/neighbor/oapi_apikeys_history"));
        assert!(!text.contains("private-") && !text.contains(RAW_KEY));
        server.abort();
    }
}
