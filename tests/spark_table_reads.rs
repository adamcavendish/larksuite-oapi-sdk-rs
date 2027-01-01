mod common;

use std::sync::Mutex;

use common::{
    http_response, http_response_with_headers, mock_server_with_binary_responses,
    mock_server_with_gated_chunked_body, mock_server_with_requests, read_request_parts, success,
};
use larksuite_oapi_sdk_rs::service::spark::v1::{
    SparkEnvironment, SparkTableExportFormat, SparkTableExportQuery, SparkTableImportRequest,
    SparkTableListQuery, SparkTableSchemaQuery,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::json;
use tokio::io::{AsyncWriteExt, BufReader};
use tracing_subscriber::fmt::MakeWriter;

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .max_attempts(1)
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("spark-user".into()),
        ..Default::default()
    }
}

fn assert_read(request: &str, target: &str) {
    assert_eq!(
        request.lines().next().unwrap(),
        format!("GET {target} HTTP/1.1")
    );
    assert!(
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer spark-user\r\n")
    );
    assert!(request.split_once("\r\n\r\n").unwrap().1.is_empty());
}

#[tokio::test]
async fn table_list_follows_opaque_cursor_and_stops_at_terminal_page() {
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"data":{"has_more":true,"page_token":" cursor +/& ","items":[{"name":"orders","columns":[{"name":"id"}],"estimated_row_count":0,"size_bytes":0}]}}"#,
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"has_more":false,"page_token":"terminal","items":[{"name":"customers"}]}}"#,
        ),
    ])
    .await;
    let client = client(addr);
    let tables = client.spark().app_table;
    let query = SparkTableListQuery::new("app/a b").env("dev").page_size(1);
    let first = tables
        .list_tables(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(first.has_more, Some(true));
    let items = first.items.as_ref().unwrap();
    assert_eq!(items[0].name.as_deref(), Some("orders"));
    assert_eq!(items[0].estimated_row_count, Some(0));
    assert_eq!(items[0].size_bytes, Some(0));
    assert_eq!(
        items[0].columns.as_ref().unwrap()[0].name.as_deref(),
        Some("id")
    );
    let cursor = first.next_page_token().unwrap();
    assert_eq!(cursor, " cursor +/& ");

    let last = tables
        .list_tables(&query.page_token(cursor), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(last.has_more, Some(false));
    assert_eq!(last.page_token.as_deref(), Some("terminal"));
    assert_eq!(last.next_page_token(), None);
    assert_eq!(last.items.unwrap()[0].name.as_deref(), Some("customers"));

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_read(
        &requests[0],
        "/open-apis/spark/v1/apps/app%2Fa%20b/tables?env=dev&page_size=1",
    );
    assert_read(
        &requests[1],
        "/open-apis/spark/v1/apps/app%2Fa%20b/tables?env=dev&page_size=1&page_token=+cursor+%2B%2F%26+",
    );
    handle.abort();
}

#[tokio::test]
async fn table_schema_accepts_structured_and_ddl_only_responses() {
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"data":{
                "name":"orders/active","description":"Current orders",
                "columns":[{"name":"id","data_type":"int8","is_primary_key":true,"is_allow_null":false,"default_value":""}],
                "indexes":[{"name":"orders_pkey","type":"btree","columns":["id"],"definition":"CREATE UNIQUE INDEX ..."}],
                "constraints":[{"name":"orders_customer_fkey","type":"foreign_key","columns":["customer_id"],"referenced_table":"customers","referenced_columns":["id"]}],
                "estimated_row_count":1200,"size_bytes":81920
            }}"#,
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"ddl":"CREATE TABLE orders (id bigint);\n"}}"#,
        ),
    ])
    .await;
    let client = client(addr);
    let tables = client.spark().app_table;
    let query = SparkTableSchemaQuery::new("app/a", "orders/active");
    let schema = tables
        .get_table_schema(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(schema.table.name.as_deref(), Some("orders/active"));
    assert_eq!(schema.table.size_bytes, Some(81920));
    assert_eq!(schema.ddl, None);
    let column = &schema.table.columns.as_ref().unwrap()[0];
    assert_eq!(column.data_type.as_deref(), Some("int8"));
    assert_eq!(column.is_allow_null, Some(false));
    assert_eq!(column.default_value.as_deref(), Some(""));
    let index = &schema.table.indexes.as_ref().unwrap()[0];
    assert_eq!(index.index_type.as_deref(), Some("btree"));
    assert_eq!(index.columns.as_deref().unwrap(), ["id"]);
    let constraint = &schema.table.constraints.as_ref().unwrap()[0];
    assert_eq!(constraint.constraint_type.as_deref(), Some("foreign_key"));
    assert_eq!(constraint.referenced_table.as_deref(), Some("customers"));
    assert_eq!(constraint.referenced_columns.as_deref().unwrap(), ["id"]);

    let ddl = tables
        .get_table_schema(&query.env("online").ddl(), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        ddl.ddl.as_deref(),
        Some("CREATE TABLE orders (id bigint);\n")
    );
    assert!(ddl.table.columns.is_none());

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_read(
        &requests[0],
        "/open-apis/spark/v1/apps/app%2Fa/tables/orders%2Factive",
    );
    assert_read(
        &requests[1],
        "/open-apis/spark/v1/apps/app%2Fa/tables/orders%2Factive?env=online&format=ddl",
    );
    handle.abort();
}

#[tokio::test]
async fn table_list_omits_unset_options_and_legacy_reads_still_return_json() {
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"data":{"has_more":true,"page_token":""}}"#,
        ),
        http_response(200, r#"{"code":0,"data":{"future":"list"}}"#),
        http_response(200, r#"{"code":0,"data":{"future":"detail"}}"#),
    ])
    .await;
    let client = client(addr);
    let tables = client.spark().app_table;
    let page = tables
        .list_tables(&SparkTableListQuery::new("app_a"), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(page.next_page_token(), None);
    let legacy_list = tables.get_table_list("app_a", &user()).await.unwrap();
    let legacy_detail = tables
        .get_table_detail("app_a", "orders", &user())
        .await
        .unwrap();
    assert_eq!(legacy_list.data.unwrap().as_value()["future"], "list");
    assert_eq!(legacy_detail.data.unwrap().as_value()["future"], "detail");

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert_read(&requests[0], "/open-apis/spark/v1/apps/app_a/tables");
    assert_read(&requests[1], "/open-apis/spark/v1/apps/app_a/tables");
    assert_read(&requests[2], "/open-apis/spark/v1/apps/app_a/tables/orders");
    handle.abort();
}

#[tokio::test]
async fn table_reads_require_a_user_token_and_keep_platform_errors() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":99991672,"msg":"permission denied"}"#,
    )])
    .await;
    let client = client(addr);
    let tables = client.spark().app_table;
    let list = SparkTableListQuery::new("app_a");
    let schema = SparkTableSchemaQuery::new("app_a", "orders");
    for token in [None, Some(" \t ")] {
        let option = RequestOption {
            user_access_token: token.map(Into::into),
            tenant_access_token: Some("unused-tenant-token".into()),
            ..Default::default()
        };
        assert!(matches!(
            tables.list_tables(&list, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            tables.get_table_schema(&schema, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());

    let error = tables.get_table_schema(&schema, &user()).await.unwrap_err();
    assert!(matches!(
        error,
        LarkError::Api(ref error) if error.code == 99991672 && error.msg == "permission denied"
    ));
    assert_eq!(requests.lock().unwrap().len(), 1);
    handle.abort();
}

#[tokio::test]
async fn export_preserves_file_bytes_and_formats_without_a_count_request() {
    let mut csv = b"HTTP/1.1 200 OK\r\nContent-Type: text/csv\r\nContent-Disposition: attachment; filename=orders.csv\r\nContent-Length: 5\r\n\r\n".to_vec();
    csv.extend_from_slice(b"id\n\xff\n");
    let rows = r#"[{"code":1254043,"msg":"ordinary columns"}]"#;
    let (addr, server, requests) = mock_server_with_binary_responses(vec![
        csv,
        http_response(200, rows).into_bytes(),
        http_response_with_headers(200, "Content-Type: text/plain\r\n", "INSERT INTO orders")
            .into_bytes(),
    ])
    .await;
    let sdk = client(addr);
    let tables = sdk.spark().app_table;
    let query = SparkTableExportQuery::new("app/a %中", "sales +/2026");
    let file = tables.export_data(&query, &user()).await.unwrap();
    assert_eq!(file.file_name.as_deref(), Some("orders.csv"));
    assert_eq!(file.data, b"id\n\xff\n");
    assert_eq!(file.api_resp.raw_body, file.data);
    let json = query
        .env(SparkEnvironment::Online)
        .format(SparkTableExportFormat::Json)
        .limit(1);
    let file = tables.export_data(&json, &user()).await.unwrap();
    assert_eq!(file.data, rows.as_bytes());
    let sql = query
        .env(SparkEnvironment::Dev)
        .format(SparkTableExportFormat::Sql);
    assert_eq!(
        tables.export_data(&sql, &user()).await.unwrap().data,
        b"INSERT INTO orders"
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for (request, params) in requests.iter().zip([
        "format=csv&limit=5000",
        "env=online&format=json&limit=1",
        "env=dev&format=sql&limit=5000",
    ]) {
        assert_read(
            request,
            &format!(
                "/open-apis/spark/v1/apps/app%2Fa%20%25%E4%B8%AD/db/data_export?{params}&table=sales+%2B%2F2026"
            ),
        );
    }
    server.abort();
}

#[tokio::test]
async fn export_rejects_partial_files_and_bounds_chunked_downloads() {
    let bytes = "x".repeat(1024 * 1024);
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(206, "X-Request-Id: partial-id\r\n", "partial"),
        http_response_with_headers(200, "Content-Type: text/csv\r\n", &bytes),
    ])
    .await;
    let sdk = client(addr);
    let query = SparkTableExportQuery::new("app_x", "orders");
    let tables = sdk.spark().app_table;
    let error = tables.export_data(&query, &user()).await.unwrap_err();
    assert!(error.to_string().contains("partial-id"));
    assert_eq!(
        tables
            .export_data(&query, &user())
            .await
            .unwrap()
            .data
            .len(),
        bytes.len()
    );
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();

    // Do not wait for the final chunk once the limit has been exceeded.
    let oversized = format!("{bytes}x");
    let (addr, server, _, _release) = mock_server_with_gated_chunked_body(
        200,
        "Content-Type: text/csv\r\nX-Request-Id: large-id\r\n",
        &oversized,
        vec!["last"],
    )
    .await;
    let sdk = client(addr);
    let error = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        sdk.spark().app_table.export_data(&query, &user()),
    )
    .await
    .expect("export waited beyond the size limit")
    .unwrap_err();
    assert!(error.to_string().contains("large-id"));
    assert!(matches!(
        error.transport(),
        Some(larksuite_oapi_sdk_rs::TransportError::Body {
            reason: larksuite_oapi_sdk_rs::BodyFailure::TooLarge,
            ..
        })
    ));
    server.abort();
}

#[tokio::test]
async fn import_sends_exact_multipart_bytes_and_keeps_the_table_in_the_query() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let sdk = client(listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let request = read_request_parts(&mut BufReader::new(&mut stream))
            .await
            .unwrap();
        stream
            .write_all(success(json!({"table":"reported","rows":0})).as_bytes())
            .await
            .unwrap();
        request
    });
    let data = b"id\n\x00\xff\n";
    let request =
        SparkTableImportRequest::new("app/a %中", "sales +/2026", "rows.CSV", data.to_vec())
            .env(SparkEnvironment::Dev);
    let result = sdk
        .spark()
        .app_table
        .import_data(request, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(result.table.as_deref(), Some("reported"));
    assert_eq!(result.rows, Some(0));
    let (headers, body) = server.await.unwrap();
    assert_eq!(
        headers.lines().next().unwrap(),
        "POST /open-apis/spark/v1/apps/app%2Fa%20%25%E4%B8%AD/db/data_import?env=dev&table=sales+%2B%2F2026 HTTP/1.1"
    );
    assert!(headers.contains("authorization: Bearer spark-user\r\n"));
    let boundary = headers
        .lines()
        .find_map(|line| line.strip_prefix("content-type: multipart/form-data; boundary="))
        .unwrap()
        .trim_matches('"');
    assert!(!boundary.is_empty());
    let text = String::from_utf8_lossy(&body);
    assert_eq!(text.matches(&format!("--{boundary}")).count(), 3);
    assert!(text.contains("name=\"file_name\"\r\n\r\nrows.CSV\r\n"));
    assert!(text.contains("name=\"file\"; filename=\"rows.CSV\""));
    let mut ending = b"\r\n\r\n".to_vec();
    ending.extend_from_slice(data);
    ending.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    assert!(body.ends_with(&ending));
}

#[tokio::test]
async fn import_keeps_missing_counts_and_sends_no_implicit_environment() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let request =
        SparkTableImportRequest::new("app_x", "orders", "rows.json", vec![b' '; 1024 * 1024]);
    let data = sdk
        .spark()
        .app_table
        .import_data(request, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.rows, None);
    assert_eq!(data.table, None);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with(
        "POST /open-apis/spark/v1/apps/app_x/db/data_import?table=orders HTTP/1.1\r\n"
    ));
    server.abort();
}

#[tokio::test]
async fn import_never_replays_but_export_retries_gateway_timeouts() {
    let timeout = http_response_with_headers(
        504,
        "X-Request-Id: timeout-id\r\n",
        r#"{"code":123,"msg":"private-echo"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        timeout.clone(),
        http_response_with_headers(307, "Location: /redirected\r\n", ""),
        timeout,
        http_response_with_headers(200, "Content-Type: text/csv\r\n", "id\n"),
    ])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
        .build()
        .unwrap();
    let tables = sdk.spark().app_table;
    let import = || SparkTableImportRequest::new("app_x", "orders", "orders.csv", b"id\n".to_vec());
    let error = tables.import_data(import(), &user()).await.unwrap_err();
    assert!(matches!(
        error,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
    ));
    assert!(error.to_string().contains("timeout-id"));
    assert!(!format!("{error:?} {error}").contains("private-"));
    assert_eq!(requests.lock().unwrap().len(), 1);
    assert!(matches!(
        tables.import_data(import(), &user()).await,
        Err(LarkError::Transport(_))
    ));
    assert_eq!(requests.lock().unwrap().len(), 2);
    let result = tables
        .export_data(&SparkTableExportQuery::new("app_x", "orders"), &user())
        .await
        .unwrap();
    assert_eq!(result.data, b"id\n");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for request in &requests[2..] {
        assert_read(
            request,
            "/open-apis/spark/v1/apps/app_x/db/data_export?format=csv&limit=5000&table=orders",
        );
    }
    server.abort();
}

#[tokio::test]
async fn transfers_validate_destinations_credentials_and_file_limits_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let tables = sdk.spark().app_table;
    let query = SparkTableExportQuery::new("app_x", "orders");
    let import = || SparkTableImportRequest::new("app_x", "orders", "rows.csv", vec![1]);
    let mut headers = http::HeaderMap::new();
    headers.insert("Authorization", "Bearer override".parse().unwrap());
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    for (client, option) in [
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
                ..Default::default()
            },
        ),
        (
            &sdk,
            RequestOption {
                headers: Some(headers),
                ..user()
            },
        ),
        (&overridden, user()),
    ] {
        let resource = client.spark().app_table;
        assert!(matches!(
            resource.export_data(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            resource.import_data(import(), &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for query in [
        query.limit(0),
        query.limit(5001),
        SparkTableExportQuery::new("..", "orders"),
        SparkTableExportQuery::new("app_x", " "),
    ] {
        assert!(matches!(
            tables.export_data(&query, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for name in [
        "file.sql",
        "file",
        ".json",
        "dir/rows.csv",
        "dir\\rows.csv",
        "bad\".json",
        "bad\r\n.csv",
    ] {
        let invalid = SparkTableImportRequest::new("app_x", "orders", name, vec![1]);
        assert!(matches!(
            tables.import_data(invalid, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for invalid in [
        SparkTableImportRequest::new(".", "orders", "rows.csv", vec![1]),
        SparkTableImportRequest::new("app_x", " ", "rows.csv", vec![1]),
        SparkTableImportRequest::new("app_x", "orders", "rows.csv", vec![0; 1024 * 1024 + 1]),
    ] {
        assert!(matches!(
            tables.import_data(invalid, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let download = RequestOption {
        file_download: true,
        ..user()
    };
    assert!(matches!(
        tables.import_data(import(), &download).await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn transfer_diagnostics_redact_typed_and_raw_calls_and_keep_error_ids() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let error = r#"  {"code":1254043,"msg":"private-echo","data":"private-invalid"}"#;
    let rejected = http_response_with_headers(
        200,
        "Content-Type: application/octet-stream\r\nX-Request-Id: safe-id\r\n",
        error,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        rejected.clone(),
        http_response_with_headers(
            403,
            "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
            error,
        ),
        rejected.clone(),
        rejected.clone(),
        rejected,
        success(json!({"rows":"private-invalid"})),
        success(json!({})),
    ])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let tables = sdk.spark().app_table;
    let export = SparkTableExportQuery::new("private-app", "private-table");
    let import = || {
        SparkTableImportRequest::new(
            "private-app",
            "private-table",
            "private-name.csv",
            b"private-rows".to_vec(),
        )
    };
    let mut errors = vec![
        tables.export_data(&export, &user()).await.unwrap_err(),
        tables.export_data(&export, &user()).await.unwrap_err(),
        tables.import_data(import(), &user()).await.unwrap_err(),
    ];
    for (method, path) in [
        (
            http::Method::GET,
            "/gateway/open-apis/spark/v1/apps/private-app/db/./data_export?table=private-table",
        ),
        (
            http::Method::POST,
            "/gateway/open-apis/spark/v1/apps/private-app/db/extra/%2e%2e/data_import/",
        ),
    ] {
        let mut req = ApiReq::new(method, path);
        if req.http_method == http::Method::POST {
            req.body = Some(ReqBody::Json(json!({"input":"private-rows"}).into()));
        }
        errors.push(
            sdk.raw_request_typed_with_token::<serde_json::Value>(
                req,
                AccessTokenType::User,
                &user(),
            )
            .await
            .unwrap_err(),
        );
    }
    for error in errors {
        assert!(!format!("{error:?} {error}").contains("private-"));
        let LarkError::Api(api) = error else {
            panic!("expected API rejection")
        };
        assert_eq!(api.code, 1254043);
        assert_eq!(api.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let malformed = tables.import_data(import(), &user()).await.unwrap_err();
    assert!(!format!("{malformed:?} {malformed}").contains("private-"));
    assert!(matches!(malformed, LarkError::Transport(_)));
    tables
        .list_tables(&SparkTableListQuery::new("neighbor"), &user())
        .await
        .unwrap();
    assert_eq!(requests.lock().unwrap().len(), 7);
    let logs = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&logs);
    assert!(logs.contains("/open-apis/spark/v1/apps/:app_id/db/data_export"));
    assert!(logs.contains("/open-apis/spark/v1/apps/:app_id/db/data_import"));
    assert!(logs.contains("/neighbor/tables"));
    assert!(!logs.contains("private-"));
    server.abort();
}
