mod common;

use common::{http_response, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::spark::v1::{SparkTableListQuery, SparkTableSchemaQuery};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .max_retries(1)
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
