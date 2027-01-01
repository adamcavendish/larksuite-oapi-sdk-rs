mod common;

use std::io::{self, Write};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, OnceLock};

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::spark::v1::{SparkSqlRequest, SparkSqlStatements};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::{Value, json};

fn client(addr: SocketAddr) -> LarkClient {
    logs();
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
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

fn result_response(result: &str) -> String {
    http_response(
        200,
        &json!({"code": 0, "data": {"result": result}}).to_string(),
    )
}

#[tokio::test]
async fn execute_sql_sends_only_explicit_options_and_decodes_both_result_formats() {
    let structured = r#"[{"sql_type":"SELECT","data":"[]","record_count":0},{"sql_type":"UPDATE","affected_rows":2},{"sql_type":"ERROR","data":"{\"code\":\"k_dl_000002\"}"}]"#;
    let legacy = r#"["[{\"id\":7}]",""]"#;
    let unknown = "future result format";
    let (addr, handle, requests) = mock_server_with_requests(vec![
        result_response(structured),
        result_response(legacy),
        result_response(unknown),
        result_response(""),
        http_response(200, r#"{"code":0,"data":{}}"#),
    ])
    .await;
    let client = client(addr);
    let app = client.spark().app;
    let option = user();
    let sql = " SELECT 1;\n";
    let request = SparkSqlRequest::new("app/a b", sql);

    let result = app
        .execute_sql(&request.env("dev").transactional(false), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(result.result.as_deref(), Some(structured));
    let Some(SparkSqlStatements::Structured(items)) = result.statements().unwrap() else {
        panic!("expected structured statements");
    };
    assert_eq!(items[0].sql_type, "SELECT");
    assert_eq!(items[0].data.as_deref(), Some("[]"));
    assert_eq!(items[0].record_count, Some(0));
    assert_eq!(items[1].sql_type, "UPDATE");
    assert_eq!(items[1].affected_rows, Some(2));
    assert_eq!(items[2].sql_type, "ERROR");
    assert_eq!(items[2].data.as_deref(), Some(r#"{"code":"k_dl_000002"}"#));

    let result = app
        .execute_sql(&request.env("online").transactional(true), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    let Some(SparkSqlStatements::Legacy(items)) = result.statements().unwrap() else {
        panic!("expected legacy statements");
    };
    assert_eq!(items, [r#"[{"id":7}]"#, ""]);

    let result = app
        .execute_sql(&request, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(result.statements().is_err());
    assert_eq!(result.result.as_deref(), Some(unknown));

    for expected in [Some(""), None] {
        let result = app
            .execute_sql(&request, &option)
            .await
            .unwrap()
            .data
            .unwrap();
        assert!(result.statements().unwrap().is_none());
        assert_eq!(result.result.as_deref(), expected);
    }

    let requests = requests.lock().unwrap();
    let queries = [
        "?env=dev&transactional=false",
        "?env=online&transactional=true",
        "",
        "",
        "",
    ];
    assert_eq!(requests.len(), queries.len());
    for (request, query) in requests.iter().zip(queries) {
        assert_eq!(
            request.lines().next().unwrap(),
            format!("POST /open-apis/spark/v1/apps/app%2Fa%20b/sql_commands{query} HTTP/1.1")
        );
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer spark-user\r\n")
        );
        let body: Value = serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body, json!({"sql": sql}));
    }
    handle.abort();
}

#[tokio::test]
async fn execute_sql_rejects_missing_user_token_or_invalid_input_without_io() {
    let (addr, handle, requests) = mock_server_with_requests(vec![result_response("")]).await;
    let client = client(addr);
    let app = client.spark().app;
    let tenant = RequestOption {
        tenant_access_token: Some("tenant-token".into()),
        ..Default::default()
    };
    let user = user();
    for (request, option) in [
        (SparkSqlRequest::new("app", "SELECT 1"), &tenant),
        (SparkSqlRequest::new("..", "SELECT 1"), &user),
        (SparkSqlRequest::new("app", " \n "), &user),
    ] {
        assert!(matches!(
            app.execute_sql(&request, option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    handle.abort();
}

#[tokio::test]
async fn execute_sql_never_replays_after_a_redirect_or_ambiguous_failure() {
    for response in [
        http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
        http_response(504, ""),
        String::new(),
    ] {
        let (addr, handle, requests) =
            mock_server_with_requests(vec![response, result_response("")]).await;
        let result = client(addr)
            .spark()
            .app
            .execute_sql(&SparkSqlRequest::new("app", "SELECT 1"), &user())
            .await;
        assert!(result.is_err());
        assert_eq!(requests.lock().unwrap().len(), 1);
        handle.abort();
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

fn logs() -> &'static Logs {
    static LOGS: OnceLock<Logs> = OnceLock::new();
    LOGS.get_or_init(|| {
        let logs = Logs::default();
        let writer = logs.clone();
        tracing::subscriber::set_global_default(
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::DEBUG)
                .with_writer(move || writer.clone())
                .finish(),
        )
        .unwrap();
        logs
    })
}

#[tokio::test]
async fn execute_sql_redacts_logs_and_platform_errors() {
    let sql = "SELECT 'private-query-text'";
    let result = "private-result-text";
    let (addr, handle, requests) = mock_server_with_requests(vec![
        result_response(result),
        http_response_with_headers(
            200,
            "X-Request-Id: sql-rejection-id\r\n",
            &json!({"code": 123, "msg": sql, "data": result}).to_string(),
        ),
    ])
    .await;

    let client = client(addr);
    let app = client.spark().app;
    let request = SparkSqlRequest::new("app", sql);
    assert_eq!(
        app.execute_sql(&request, &user())
            .await
            .unwrap()
            .data
            .unwrap()
            .result
            .as_deref(),
        Some(result)
    );
    let err = app.execute_sql(&request, &user()).await.unwrap_err();
    let LarkError::Api(error) = err else {
        panic!("expected a platform error, got {err}");
    };
    assert_eq!(error.code, 123);
    assert_eq!(error.msg, "Spark SQL request rejected (HTTP 200)");
    assert_eq!(
        error.error.unwrap().log_id.as_deref(),
        Some("sql-rejection-id")
    );

    let captured = logs().0.lock().unwrap();
    let text = String::from_utf8_lossy(&captured);
    let url = format!("url=http://{addr}/open-apis/spark/v1/apps/app/sql_commands");
    let lines: Vec<_> = text.lines().filter(|line| line.contains(&url)).collect();
    assert!(
        lines.iter().any(|line| line.contains("lark.request"))
            && lines.iter().any(|line| line.contains("lark.response")),
        "{lines:?}"
    );
    assert!(
        !text.contains("private-query-text") && !text.contains(result),
        "{text}"
    );
    assert_eq!(requests.lock().unwrap().len(), 2);
    handle.abort();
}
