mod common;
#[path = "base_v3_management/roles.rs"]
mod roles;
#[path = "base_v3_management/sharing.rs"]
mod sharing;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use http::Method;
use larksuite_oapi_sdk_rs::service::base::v3::{
    CopyBaseReqBody, CreateBaseReqBody, CreateSidebarBlockReqBody, MoveSidebarBlockReqBody,
    SidebarBlockType,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::{Value, json};

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("cli_example", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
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

fn check_request(req: &str, target: &str, token: &str, expected: Option<Value>) {
    check(req, target, token, expected);
    let values: Vec<_> = req
        .lines()
        .filter_map(|s| s.strip_prefix("x-app-id: "))
        .collect();
    assert_eq!(values, ["cli_example"]);
}

async fn check_redaction(routes: &[(Method, &str)]) {
    use std::sync::Mutex;
    #[derive(Clone, Default)]
    struct Output(std::sync::Arc<Mutex<Vec<u8>>>);
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Output {
        type Writer = tracing_subscriber::fmt::writer::MutexGuardWriter<'a, Vec<u8>>;
        fn make_writer(&'a self) -> Self::Writer {
            self.0.make_writer()
        }
    }
    let logs = Output::default();
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(logs.clone())
            .finish(),
    );
    let (addr, server, _) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        r#"{"code":123,"msg":"private-message","error":{"message":"private-detail"}}"#,
    )])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/open-apis"))
        .log_req_at_debug()
        .build()
        .unwrap();
    for (method, path) in routes {
        let mut req = ApiReq::new(method.clone(), format!("/base/v3/{path}?k=private-key"));
        if method == Method::POST || method == Method::PUT {
            req.body = Some(ReqBody::json(&json!({"name":"private-name"})).unwrap());
        }
        let err = sdk
            .raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &user())
            .await
            .unwrap_err();
        assert!(!format!("{err:?}").contains("private-"));
        let LarkError::Api(error) = err else {
            panic!("expected rejection")
        };
        assert_eq!(error.code, 123);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let logs = logs.0.lock().unwrap();
    let text = String::from_utf8_lossy(&logs);
    assert_eq!(text.matches("lark.request method=").count(), routes.len());
    assert!(!text.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn create_and_copy_return_document_tokens_without_follow_up_writes() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"app_token":"app_new","name":"Demo","table_id":"tbl1"})),
        success(json!({"base_token":"bas_copy","app_token":"other","url":"https://example.org"})),
        success(json!({"base_token":" ","app_token":"app_fallback"})),
    ])
    .await;
    let sdk = client(addr);
    let base = sdk.base_v3();
    let mut headers = http::HeaderMap::new();
    headers.insert("x-app-id", "caller".parse().unwrap());
    let opt = RequestOption {
        headers: Some(headers),
        ..tenant()
    };
    let new = base
        .create(
            &CreateBaseReqBody::new("Demo")
                .folder_token("folder")
                .time_zone("Asia/Shanghai"),
            &opt,
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(new.token(), Some("app_new"));
    assert_eq!(new.extra["table_id"].as_str(), Some("tbl1"));
    assert_eq!(opt.headers.unwrap()["x-app-id"], "caller");
    let copy = base
        .copy(
            "src/?",
            &CopyBaseReqBody::new()
                .name("Archive")
                .without_content()
                .folder_token("other")
                .time_zone("UTC"),
            &user(),
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(copy.token(), Some("bas_copy"));
    assert_eq!(copy.url.as_deref(), Some("https://example.org"));
    let full = base
        .copy("src", &CopyBaseReqBody::new(), &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(full.token(), Some("app_fallback"));
    let req = requests.lock().unwrap();
    assert_eq!(req.len(), 3);
    check_request(
        &req[0],
        "POST /open-apis/base/v3/bases",
        "tenant",
        Some(json!({"name":"Demo","folder_token":"folder","time_zone":"Asia/Shanghai"})),
    );
    check_request(
        &req[1],
        "POST /open-apis/base/v3/bases/src%2F%3F/copy",
        "user",
        Some(
            json!({"name":"Archive","without_content":true,"folder_token":"other","time_zone":"UTC"}),
        ),
    );
    check_request(
        &req[2],
        "POST /open-apis/base/v3/bases/src/copy",
        "tenant",
        Some(json!({})),
    );
    server.abort();
}

#[tokio::test]
async fn sidebar_reads_retry_and_moves_keep_root_distinct_from_an_omitted_parent() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!({"blocks":[{"block_id":"blk1","type":"future","extra_key":12}],"total":1})),
        success(json!({"blocks":[],"total":0})),
        success(json!({"block_id":"blk2","type":"docx","name":"Notes"})),
        success(json!({"block_id":"blk2","parent_id":"folder"})),
        success(json!({"block_id":"blk2","parent_id":null})),
        success(json!({"name":"Reports"})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let sdk = client(addr);
    let sidebar = sdk.base_v3().sidebar();
    let list = sidebar
        .list("b", None, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(list.total, Some(1));
    let blocks = list.blocks.unwrap();
    assert_eq!(blocks[0].block_type.as_deref(), Some("future"));
    assert_eq!(blocks[0].extra["extra_key"].as_i64(), Some(12));
    sidebar.list("b", Some("folder"), &tenant()).await.unwrap();
    let doc = sidebar
        .create(
            "b",
            &CreateSidebarBlockReqBody::new(SidebarBlockType::Docx, "Notes").parent_id("p"),
            &tenant(),
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(doc.block_id.as_deref(), Some("blk2"));
    sidebar
        .move_to(
            "b",
            "blk2",
            &MoveSidebarBlockReqBody::under("folder").after("one"),
            &user(),
        )
        .await
        .unwrap();
    sidebar
        .move_to(
            "b",
            "blk2",
            &MoveSidebarBlockReqBody::root()
                .after("ignored")
                .before("two"),
            &tenant(),
        )
        .await
        .unwrap();
    sidebar
        .rename("b", "id/#", "Reports", &tenant())
        .await
        .unwrap();
    assert!(
        sidebar
            .delete("b", "blk2", &user())
            .await
            .unwrap()
            .success()
    );
    let req = requests.lock().unwrap();
    assert_eq!(req.len(), 8);
    for r in &req[..2] {
        check_request(
            r,
            "POST /open-apis/base/v3/bases/b/blocks/list",
            "user",
            Some(json!({})),
        );
    }
    check_request(
        &req[2],
        "POST /open-apis/base/v3/bases/b/blocks/list",
        "tenant",
        Some(json!({"parent_id":"folder"})),
    );
    check_request(
        &req[3],
        "POST /open-apis/base/v3/bases/b/blocks",
        "tenant",
        Some(json!({"name":"Notes","type":"docx","parent_id":"p"})),
    );
    check_request(
        &req[4],
        "POST /open-apis/base/v3/bases/b/blocks/blk2/move",
        "user",
        Some(json!({"parent_id":"folder","after_id":"one"})),
    );
    check_request(
        &req[5],
        "POST /open-apis/base/v3/bases/b/blocks/blk2/move",
        "tenant",
        Some(json!({"parent_id":null,"before_id":"two"})),
    );
    check_request(
        &req[6],
        "POST /open-apis/base/v3/bases/b/blocks/id%2F%23/rename",
        "tenant",
        Some(json!({"name":"Reports"})),
    );
    check_request(
        &req[7],
        "DELETE /open-apis/base/v3/bases/b/blocks/blk2",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn document_and_block_writes_reject_bad_inputs_and_never_replay() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(504, "")]).await;
    let sdk = client(addr);
    let base = sdk.base_v3();
    let sidebar = base.sidebar();
    let opt = user();
    let block = CreateSidebarBlockReqBody::new(SidebarBlockType::Folder, "Docs");
    for err in [
        base.create(&CreateBaseReqBody::new(" "), &opt)
            .await
            .unwrap_err(),
        base.copy("b", &CopyBaseReqBody::new().folder_token(""), &opt)
            .await
            .unwrap_err(),
        sidebar.create("..", &block, &opt).await.unwrap_err(),
        sidebar.list("b", Some(" "), &opt).await.unwrap_err(),
        sidebar
            .move_to("b", "id", &MoveSidebarBlockReqBody::root().after(""), &opt)
            .await
            .unwrap_err(),
        sidebar.rename("b", "id", " ", &opt).await.unwrap_err(),
        sidebar.delete("b", ".", &opt).await.unwrap_err(),
        base.copy(
            "b",
            &CopyBaseReqBody::new(),
            &RequestOption {
                file_download: true,
                ..user()
            },
        )
        .await
        .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    for err in [
        base.create(&CreateBaseReqBody::new("Demo"), &opt)
            .await
            .unwrap_err(),
        base.copy("b", &CopyBaseReqBody::new(), &opt)
            .await
            .unwrap_err(),
        sidebar.create("b", &block, &opt).await.unwrap_err(),
        sidebar
            .move_to("b", "id", &MoveSidebarBlockReqBody::root(), &opt)
            .await
            .unwrap_err(),
        sidebar.rename("b", "id", "New", &opt).await.unwrap_err(),
        sidebar.delete("b", "id", &opt).await.unwrap_err(),
    ] {
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
        ));
    }
    assert_eq!(requests.lock().unwrap().len(), 6);
    server.abort();
}

#[tokio::test]
async fn raw_document_and_block_routes_redact_payloads_and_paths() {
    check_redaction(&[
        (Method::POST, "bases"),
        (Method::POST, "bases/private-base/copy/"),
        (Method::POST, "bases/private-base/blocks/list"),
        (Method::POST, "bases/private-base/blocks"),
        (Method::POST, "bases/private-base/blocks/open-apis/move"),
        (Method::POST, "bases/open-apis/blocks/private-id/%2e/rename"),
        (Method::DELETE, "bases/private-base/blocks/private-id"),
    ])
    .await;
}
