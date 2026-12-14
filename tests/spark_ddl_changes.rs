mod common;

use std::net::SocketAddr;
use std::sync::{Mutex, Once};

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::spark::v1::{SparkDdlChangeQuery, SparkDdlOperator};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn client(addr: SocketAddr) -> LarkClient {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        tracing::subscriber::set_global_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::DEBUG)
                .with_writer(|| LOGS.make_writer())
                .finish(),
        )
        .unwrap();
    });
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("spark-user".into()),
        ..Default::default()
    }
}

fn assert_read(request: &str, path: &str, params: &[(&str, &str)]) {
    let (headers, body) = request.split_once("\r\n\r\n").unwrap();
    let target = headers
        .lines()
        .next()
        .unwrap()
        .strip_prefix("GET ")
        .unwrap()
        .strip_suffix(" HTTP/1.1")
        .unwrap();
    let (actual_path, query) = target.split_once('?').unwrap();
    assert_eq!(actual_path, path);
    let query: Vec<_> = url::form_urlencoded::parse(query.as_bytes()).collect();
    assert_eq!(query.len(), params.len(), "{query:?}");
    for (name, value) in params {
        assert!(
            query
                .iter()
                .any(|(key, val)| key.as_ref() == *name && val.as_ref() == *value),
            "missing {name}={value} in {query:?}"
        );
    }
    assert!(
        headers
            .to_ascii_lowercase()
            .contains("\r\nauthorization: bearer spark-user")
    );
    assert!(body.is_empty());
}

#[tokio::test]
async fn ddl_history_applies_filters_and_follows_the_opaque_cursor() {
    let statement = "ALTER TABLE orders\nADD COLUMN note text;\n";
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            &json!({"code": 0, "data": {
                "has_more": true,
                "page_token": " cursor +/& ",
                "items": [{
                    "change_id": "01J",
                    "changed_at": "2026-04-15T10:30:00Z",
                    "operator": r#"{"id":"7311","name":"alice"}"#,
                    "target_table": "orders",
                    "change_type": "ALTER_TABLE",
                    "summary": "add column",
                    "statement": statement,
                }],
            }})
            .to_string(),
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"has_more":false,"page_token":"terminal","items":[{"operator":" system-user ","change_type":"FUTURE_TYPE"},{"operator":"{invalid identity"},{"operator":""},{}]}}"#,
        ),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let query = SparkDdlChangeQuery::new("app/a b")
        .env("dev")
        .table("orders/active")
        .since("2026-04-15T00:00:00+08:00")
        .until("2026-04-16T00:00:00Z")
        .page_size(1);
    let option = user();
    let first = app
        .list_ddl_changes(&query, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    let change = &first.items[0];
    assert_eq!(change.change_id.as_deref(), Some("01J"));
    assert_eq!(change.changed_at.as_deref(), Some("2026-04-15T10:30:00Z"));
    assert_eq!(change.target_table.as_deref(), Some("orders"));
    assert_eq!(change.change_type.as_deref(), Some("ALTER_TABLE"));
    assert_eq!(change.summary.as_deref(), Some("add column"));
    assert_eq!(change.statement.as_deref(), Some(statement));
    assert!(matches!(
        &change.operator,
        Some(SparkDdlOperator::Identity { id: Some(id), name: Some(name) })
            if id == "7311" && name == "alice"
    ));

    let cursor = first.next_page_token().unwrap();
    assert_eq!(cursor, " cursor +/& ");
    let last = app
        .list_ddl_changes(&query.page_token(cursor), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(last.page_token.as_deref(), Some("terminal"));
    assert_eq!(last.next_page_token(), None);
    assert_eq!(last.items[0].change_type.as_deref(), Some("FUTURE_TYPE"));
    for (change, text) in last
        .items
        .iter()
        .zip([" system-user ", "{invalid identity"])
    {
        assert!(matches!(&change.operator, Some(SparkDdlOperator::Text(raw)) if raw == text));
    }
    assert!(last.items[2].operator.is_none());
    assert!(last.items[3].operator.is_none());

    let requests = requests.lock().unwrap();
    let path = "/open-apis/spark/v1/apps/app%2Fa%20b/db/changelog_list";
    let mut params = vec![
        ("env", "dev"),
        ("table", "orders/active"),
        ("since", "2026-04-15T00:00:00+08:00"),
        ("until", "2026-04-16T00:00:00Z"),
        ("page_size", "1"),
    ];
    assert_eq!(requests.len(), 2);
    assert_read(&requests[0], path, &params);
    params.push(("page_token", cursor));
    assert_read(&requests[1], path, &params);
    handle.abort();
}

#[tokio::test]
async fn ddl_history_exact_id_miss_is_empty_and_uses_the_cli_page_size() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"data":{"items":[]}}"#,
    )])
    .await;
    let response = client(addr)
        .spark()
        .app
        .list_ddl_changes(&SparkDdlChangeQuery::new("app").change_id("id/1"), &user())
        .await
        .unwrap();
    assert!(response.success());
    let page = response.data.unwrap();
    assert!(page.items.is_empty());
    assert_eq!(page.next_page_token(), None);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_read(
        &requests[0],
        "/open-apis/spark/v1/apps/app/db/changelog_list",
        &[("change_id", "id/1"), ("page_size", "20")],
    );
    handle.abort();
}

#[tokio::test]
async fn ddl_history_rejects_invalid_input_before_sending() {
    let (addr, handle, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0,"data":{}}"#)]).await;
    let client = client(addr);
    let app = client.spark().app;
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let user = user();
    for (query, option) in [
        (SparkDdlChangeQuery::new("app"), &tenant),
        (SparkDdlChangeQuery::new(".."), &user),
        (SparkDdlChangeQuery::new("app").page_size(0), &user),
    ] {
        assert!(matches!(
            app.list_ddl_changes(&query, option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    handle.abort();
}

#[tokio::test]
async fn ddl_history_redacts_response_logs_and_platform_errors() {
    let statement = "ALTER TABLE private-ddl-statement";
    let error_detail = "private-ddl-error";
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            &json!({"code":0,"data":{"items":[{"statement":statement}]}}).to_string(),
        ),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: ddl-log-id\r\n",
            &json!({"code":123,"msg":error_detail}).to_string(),
        ),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let query = SparkDdlChangeQuery::new("app");
    let option = user();
    let response = app.list_ddl_changes(&query, &option).await.unwrap();
    assert_eq!(
        response.data.unwrap().items[0].statement.as_deref(),
        Some(statement)
    );
    let LarkError::Api(error) = app.list_ddl_changes(&query, &option).await.unwrap_err() else {
        panic!("expected a platform error");
    };
    assert_eq!(error.code, 123);
    assert_eq!(error.msg, "Spark DDL history request rejected (HTTP 200)");
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("ddl-log-id"));

    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    let url = format!("url=http://{addr}/open-apis/spark/v1/apps/app/db/changelog_list");
    assert!(
        logs.lines()
            .any(|line| line.contains("lark.response") && line.contains(&url)),
        "{logs}"
    );
    assert!(!logs.contains(statement) && !logs.contains(error_detail));
    assert_eq!(requests.lock().unwrap().len(), 2);
    handle.abort();
}
