use super::{assert_invalid, check_write, client, tenant, user};
use crate::common::{
    http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::service::base::v3::{CopyTableReqBody, TableCopyRange, TableCopyState};
use larksuite_oapi_sdk_rs::{LarkError, RequestOption};
use serde_json::json;

#[tokio::test]
async fn copy_defaults_to_schema_and_both_ranges_can_succeed_without_a_task() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"table":{"id":" tbl_copy ","name":" Template ","future":true},"state":"success"})),
        success(json!({"table":{"id":"tbl_full"},"state":" SUCCESS ","rev":42})),
    ]).await;
    let sdk = client(addr);
    let tables = sdk.base_v3().table();
    let schema = CopyTableReqBody::new(" Template ");
    let data = tables
        .copy("b/?", "Tasks /#", &schema, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.table.id.as_deref(), Some("tbl_copy"));
    assert_eq!(data.table.name.as_deref(), Some(" Template "));
    assert_eq!(data.table.extra["future"].as_bool(), Some(true));
    assert_eq!(data.state, TableCopyState::Success);
    assert_eq!(data.task_id, None);

    let all = CopyTableReqBody::new("Archive").range(TableCopyRange::All);
    let data = tables
        .copy("b", "tbl_source", &all, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.table.id.as_deref(), Some("tbl_full"));
    assert_eq!(data.state, TableCopyState::Success);
    assert_eq!(data.task_id, None);
    assert_eq!(data.extra["rev"].as_u64(), Some(42));

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check_write(
        &requests[0],
        "POST /open-apis/base/v3/bases/b%2F%3F/tables/Tasks%20%2F%23/copy",
        "user",
        Some(json!({"name":" Template ","range":"schema"})),
    );
    check_write(
        &requests[1],
        "POST /open-apis/base/v3/bases/b/tables/tbl_source/copy",
        "tenant",
        Some(json!({"name":"Archive","range":"all"})),
    );
    server.abort();
}

#[tokio::test]
async fn status_is_caller_driven_and_only_the_lookup_retries_on_timeout() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"table":{"id":"tbl_new"},"task_id":" ct1.a/b+c= ","state":"init"})),
        http_response(504, ""),
        success(json!({"table_id":" tbl_new ","state":" Process ","future":true})),
        success(json!({"table_id":"tbl_new","state":"success"})),
    ])
    .await;
    let sdk = client(addr);
    let tables = sdk.base_v3().table();
    let opt = user();
    let body = CopyTableReqBody::new("Archive").range(TableCopyRange::All);
    let submitted = tables
        .copy("b/?", "t", &body, &opt)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(submitted.state, TableCopyState::Init);
    let task_id = submitted.task_id.unwrap();
    assert_eq!(task_id, "ct1.a/b+c=");
    assert_eq!(requests.lock().unwrap().len(), 1);
    let first = tables
        .get_copy_status("b/?", &task_id, &opt)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(first.table_id, "tbl_new");
    assert_eq!(first.state, TableCopyState::Process);
    assert_eq!(first.extra["future"].as_bool(), Some(true));
    assert_eq!(requests.lock().unwrap().len(), 3);
    let last = tables
        .get_copy_status("b/?", &task_id, &opt)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(last.state, TableCopyState::Success);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check_write(
        &requests[0],
        "POST /open-apis/base/v3/bases/b%2F%3F/tables/t/copy",
        "user",
        Some(json!({"name":"Archive","range":"all"})),
    );
    for request in &requests[1..] {
        check_write(
            request,
            "POST /open-apis/base/v3/bases/b%2F%3F/copy_table_state",
            "user",
            Some(json!({"task_id":"ct1.a/b+c="})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn invalid_inputs_fail_locally_and_task_ids_are_bounded_in_bytes() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(
        json!({"table_id":"tbl_new","state":"process"}),
    )])
    .await;
    let sdk = client(addr);
    let tables = sdk.base_v3().table();
    let opt = RequestOption::default();
    let body = CopyTableReqBody::new("Archive");
    let blank = CopyTableReqBody::new(" ");
    let limit = "é".repeat(512);
    let oversized = format!("{limit}x");
    for error in [
        tables.copy("b", "t", &blank, &opt).await.unwrap_err(),
        tables.copy("b", "..", &body, &opt).await.unwrap_err(),
        tables.copy("", "t", &body, &opt).await.unwrap_err(),
        tables
            .get_copy_status(".", "private-task", &opt)
            .await
            .unwrap_err(),
        tables.get_copy_status("b", "  ", &opt).await.unwrap_err(),
        tables
            .get_copy_status("b", &oversized, &opt)
            .await
            .unwrap_err(),
    ] {
        assert_invalid(error);
    }
    assert!(requests.lock().unwrap().is_empty());
    tables
        .get_copy_status("b", &limit, &tenant())
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check_write(
        &requests[0],
        "POST /open-apis/base/v3/bases/b/copy_table_state",
        "tenant",
        Some(json!({"task_id":limit})),
    );
    server.abort();
}

#[tokio::test]
async fn malformed_success_never_implies_a_completed_or_resumable_copy() {
    let invalid_submissions = [
        json!(null),
        json!({"table":{"id":" "},"state":"success"}),
        json!({"table":{"id":"tbl"},"state":"private-state"}),
        json!({"table":{"id":"tbl"},"state":"init"}),
        json!({"table":{"id":"tbl"},"state":"process","task_id":" "}),
        json!({"table":{"id":"tbl"},"state":"init","task_id":"x".repeat(1025)}),
    ];
    let invalid_statuses = [
        json!(null),
        json!({"table_id":" ","state":"success"}),
        json!({"table_id":"tbl","state":"failed"}),
        json!({"table_id":"tbl","state":"private-state"}),
    ];
    let responses = invalid_submissions
        .iter()
        .cloned()
        .chain([json!({"table":{"id":"tbl"},"state":"init","task_id":"ct1.token"})])
        .chain(invalid_statuses.iter().cloned())
        .map(success)
        .collect();
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let sdk = client(addr);
    let tables = sdk.base_v3().table();
    let schema = CopyTableReqBody::new("Template");
    let all = CopyTableReqBody::new("Archive").range(TableCopyRange::All);
    for body in std::iter::repeat_n(&all, invalid_submissions.len()).chain([&schema]) {
        let err = tables.copy("b", "t", body, &user()).await.unwrap_err();
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::InvalidResponse { .. })
                | LarkError::MissingResponseField { .. }
                | LarkError::InvalidResponseField { .. }
        ));
        assert!(!format!("{err:?}").contains("private-"));
    }
    for _ in &invalid_statuses {
        let err = tables
            .get_copy_status("b", "private-task", &user())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::InvalidResponse { .. })
                | LarkError::MissingResponseField { .. }
                | LarkError::InvalidResponseField { .. }
        ));
        assert!(!format!("{err:?}").contains("private-"));
    }
    assert_eq!(
        requests.lock().unwrap().len(),
        invalid_submissions.len() + 1 + invalid_statuses.len()
    );
    server.abort();
}

#[tokio::test]
async fn platform_task_errors_keep_the_code_and_diagnostic_id_without_echoing_data() {
    let responses = [800070111, 800010109].map(|code| {
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
            &json!({"code":code,"msg":"private-task","data":{"state":"failed"}}).to_string(),
        )
    });
    let (addr, server, requests) = mock_server_with_requests(responses.into()).await;
    let sdk = client(addr);
    let tables = sdk.base_v3().table();
    for code in [800070111, 800010109] {
        let err = tables
            .get_copy_status("b", "private-task", &tenant())
            .await
            .unwrap_err();
        assert!(!format!("{err:?}").contains("private-"));
        let LarkError::Api(err) = err else {
            panic!("expected a platform error")
        };
        assert_eq!(err.code, code);
        assert_eq!(err.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}
