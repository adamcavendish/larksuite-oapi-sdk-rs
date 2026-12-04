mod common;

use std::collections::BTreeMap;
use std::net::SocketAddr;

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::spark::v1::ListBindableLarkAppsQuery;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

fn client(addr: SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap()
}

fn user_option() -> RequestOption {
    RequestOption {
        user_access_token: Some("integration-user".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn list_sends_user_token_and_passes_opaque_cursor_to_next_page() {
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{
                "code": 0,
                "data": {
                    "apps": [{
                        "lark_app_id": "cli_1",
                        "name": "Reports",
                        "avatar_url": "https://example.test/avatar",
                        "app_status": "future_status",
                        "console_url": "https://example.test/app/cli_1"
                    }],
                    "has_more": true,
                    "page_token": " next+/= "
                }
            }"#,
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"has_more":false,"page_token":""}}"#,
        ),
    ])
    .await;
    let client = client(addr);
    let spark = client.spark();
    let query = ListBindableLarkAppsQuery::new()
        .keyword("财务 +")
        .page(PageQuery::new().page_size(15));
    let first = spark
        .lark_integration
        .list(&query, &user_option())
        .await
        .unwrap();
    assert!(first.success());
    assert_eq!(requests.lock().unwrap().len(), 1);
    let page = first.data.unwrap();
    assert!(page.has_more);
    assert_eq!(page.page_token.as_deref(), Some(" next+/= "));
    assert_eq!(page.apps[0].lark_app_id, "cli_1");
    assert_eq!(page.apps[0].name.as_deref(), Some("Reports"));
    assert_eq!(page.apps[0].app_status.as_deref(), Some("future_status"));
    assert_eq!(
        page.apps[0].avatar_url.as_deref(),
        Some("https://example.test/avatar")
    );
    assert_eq!(
        page.apps[0].console_url.as_deref(),
        Some("https://example.test/app/cli_1")
    );

    let next_query = query.page(query.page.page_token(page.page_token.as_deref()));
    let next = spark
        .lark_integration
        .list(&next_query, &user_option())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(!next.has_more);
    assert!(next.apps.is_empty());
    assert_eq!(next.page_token.as_deref(), Some(""));

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let mut expected = BTreeMap::from([
        ("keyword".to_owned(), "财务 +".to_owned()),
        ("page_size".to_owned(), "15".to_owned()),
    ]);
    for (index, request) in requests.iter().enumerate() {
        let line = request.lines().next().unwrap();
        assert!(line.starts_with("GET "));
        let target = line.split_whitespace().nth(1).unwrap();
        let url = url::Url::parse(&format!("http://localhost{target}")).unwrap();
        assert_eq!(
            url.path(),
            "/open-apis/spark/v1/feishu-integration/available-apps"
        );
        if index == 1 {
            expected.insert("page_token".into(), " next+/= ".into());
        }
        assert_eq!(
            url.query_pairs().into_owned().collect::<BTreeMap<_, _>>(),
            expected
        );
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer integration-user\r\n")
        );
    }
    handle.abort();
}

#[tokio::test]
async fn list_omits_unset_query_and_decodes_null_apps_as_empty() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"data":{"apps":null,"has_more":false}}"#,
    )])
    .await;
    let response = client(addr)
        .spark()
        .lark_integration
        .list(&ListBindableLarkAppsQuery::new(), &user_option())
        .await
        .unwrap();
    let page = response.data.unwrap();
    assert!(page.apps.is_empty());
    assert!(page.page_token.is_none());
    assert_eq!(
        requests.lock().unwrap()[0].lines().next(),
        Some("GET /open-apis/spark/v1/feishu-integration/available-apps HTTP/1.1")
    );
    handle.abort();
}

#[tokio::test]
async fn get_encodes_app_id_and_preserves_independent_environment_states() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "X-Request-Id: spark-binding-request\r\n",
        r#"{
            "code": 0,
            "data": {
                "dev": {
                    "lark_app_id": "cli_new",
                    "secret_valid": false,
                    "audit_status": "",
                    "bound_at": "1762761600001",
                    "bound_by": "6912345678901234567"
                },
                "online": {
                    "lark_app_id": "cli_old",
                    "app_status": "enabled",
                    "audit_status": "future_audit",
                    "bound_at": 1762761600000
                },
                "consistent": false,
                "has_unpublished_change": true
            }
        }"#,
    )])
    .await;
    let response = client(addr)
        .spark()
        .lark_integration
        .get(" app_a/报告 ", &user_option())
        .await
        .unwrap();
    assert!(response.success());
    assert_eq!(
        response.api_resp.request_id(),
        Some("spark-binding-request")
    );
    let state = response.data.unwrap();
    assert_eq!(state.consistent, Some(false));
    assert_eq!(state.has_unpublished_change, Some(true));
    let dev = state.dev.unwrap();
    assert_eq!(dev.lark_app_id.as_deref(), Some("cli_new"));
    assert_eq!(dev.secret_valid, Some(false));
    assert_eq!(dev.audit_status.as_deref(), Some(""));
    assert_eq!(dev.bound_at, Some(1762761600001));
    assert_eq!(dev.bound_by.as_deref(), Some("6912345678901234567"));
    let online = state.online.unwrap();
    assert_eq!(online.lark_app_id.as_deref(), Some("cli_old"));
    assert_eq!(online.secret_valid, None);
    assert_eq!(online.audit_status.as_deref(), Some("future_audit"));
    assert_eq!(online.bound_at, Some(1762761600000));
    assert_eq!(
        requests.lock().unwrap()[0].lines().next(),
        Some("GET /open-apis/spark/v1/apps/app_a%2F%E6%8A%A5%E5%91%8A/feishu-integration HTTP/1.1")
    );
    handle.abort();
}

#[tokio::test]
async fn get_preserves_partial_and_unbound_state_and_platform_errors() {
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"data":{"dev":null,"online":{"lark_app_id":"cli_old"}}}"#,
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"consistent":false,"has_unpublished_change":false}}"#,
        ),
        http_response_with_headers(
            403,
            "X-Tt-Logid: fallback-log\r\n",
            r#"{"code":99991672,"msg":"permission denied","error":{"log_id":"spark-binding-denied"}}"#,
        ),
    ])
    .await;
    let client = client(addr);
    let spark = client.spark();
    let binding = &spark.lark_integration;
    let partial = binding
        .get("app_1", &user_option())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(partial.dev.is_none());
    assert_eq!(partial.consistent, None);
    assert_eq!(partial.has_unpublished_change, None);
    let online = partial.online.unwrap();
    assert_eq!(online.lark_app_id.as_deref(), Some("cli_old"));
    assert_eq!(online.audit_status, None);
    assert_eq!(online.bound_at, None);

    let unbound = binding
        .get("app_1", &user_option())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(unbound.dev.is_none());
    assert!(unbound.online.is_none());
    assert_eq!(unbound.consistent, Some(false));
    assert_eq!(unbound.has_unpublished_change, Some(false));

    let error = binding.get("app_1", &user_option()).await.unwrap_err();
    let LarkError::Api(error) = error else {
        panic!("expected platform error, got {error:?}");
    };
    assert_eq!(error.code, 99991672);
    assert_eq!(error.msg, "permission denied");
    assert_eq!(
        error.error.unwrap().log_id.as_deref(),
        Some("spark-binding-denied")
    );
    assert_eq!(requests.lock().unwrap().len(), 3);
    handle.abort();
}

#[tokio::test]
async fn list_preserves_platform_error_with_non_list_data() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(
        403,
        r#"{"code":99991672,"msg":"permission denied","data":[{"reason":"policy"}],"error":{"message":"Check the app's permissions","log_id":"spark-list-denied"}}"#,
    )])
    .await;
    let error = client(addr)
        .spark()
        .lark_integration
        .list(&ListBindableLarkAppsQuery::new(), &user_option())
        .await
        .unwrap_err();
    let LarkError::Api(error) = error else {
        panic!("expected platform error, got {error:?}");
    };
    assert_eq!(error.code, 99991672);
    assert_eq!(error.msg, "permission denied");
    assert_eq!(error.effective_message(), "Check the app's permissions");
    assert_eq!(
        error.error.unwrap().log_id.as_deref(),
        Some("spark-list-denied")
    );
    assert_eq!(requests.lock().unwrap().len(), 1);
    handle.abort();
}

#[tokio::test]
async fn get_preserves_header_only_log_id_on_platform_error() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response_with_headers(
        403,
        "X-Tt-Logid: spark-binding-header\r\n",
        r#"{"code":99991672,"msg":"permission denied"}"#,
    )])
    .await;
    let error = client(addr)
        .spark()
        .lark_integration
        .get("app_1", &user_option())
        .await
        .unwrap_err();
    let LarkError::Api(error) = error else {
        panic!("expected platform error, got {error:?}");
    };
    assert_eq!(error.code, 99991672);
    assert_eq!(error.msg, "permission denied");
    assert_eq!(
        error.error.and_then(|info| info.log_id).as_deref(),
        Some("spark-binding-header")
    );
    assert_eq!(requests.lock().unwrap().len(), 1);
    handle.abort();
}

#[tokio::test]
async fn rejects_invalid_input_before_sending_a_request() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let client = client(addr);
    let spark = client.spark();
    let binding = &spark.lark_integration;
    let tenant_only = RequestOption {
        tenant_access_token: Some("tenant-only".into()),
        ..Default::default()
    };
    assert!(matches!(
        binding
            .list(&ListBindableLarkAppsQuery::new(), &tenant_only)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(matches!(
        binding.get("app_1", &tenant_only).await,
        Err(LarkError::IllegalParam(_))
    ));
    for page_size in [0, -1] {
        let query = ListBindableLarkAppsQuery::new().page(PageQuery::new().page_size(page_size));
        assert!(matches!(
            binding.list(&query, &user_option()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for app_id in ["", "app_", "cli_1", "https://example.test/page/share-token"] {
        assert!(matches!(
            binding.get(app_id, &user_option()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    handle.abort();
}
