# Query attendance by employee and workday

Use `client.attendance().user_task` with a user or tenant token and
`attendance:task:readonly`. Supply 1–50 nonblank identifiers of the same
type (`employee_id` or `employee_no`) and an inclusive range of workdays.
The SDK rejects missing or invalid YYYYMMDD dates and reversed ranges
before sending the request.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::attendance::{QueryUserTaskQuery, QueryUserTaskReqBody};

# async fn shifts(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let body = QueryUserTaskReqBody {
    user_ids: Some(vec!["E1001".into(), "E1002".into()]),
    check_date_from: Some(20261220),
    check_date_to: Some(20261221),
    need_overtime_result: Some(true),
};
let query = QueryUserTaskQuery::new(&body, "employee_no")
    .ignore_invalid_users(true)
    .include_terminated_user(false);
let response = client.attendance().user_task.query_by_query(&query, option).await?;
if let Some(data) = response.data {
    if !data.invalid_user_ids.is_empty() || !data.unauthorized_user_ids.is_empty() {
        // Flag the report as incomplete and handle each list separately.
    }
    for task in data.user_task_results {
        for shift in task.records {
            let overtime = shift.task_shift_type == Some(1);
#           let _ = overtime;
        }
    }
}
# Ok(())
# }
```

The positional `query(&body, "employee_no", option)` omits both optional
query parameters. The builder sends explicit `false` values unchanged.

- With `ignore_invalid_users(true)`, check both ID lists even on success.
  With `false`, an invalid or inaccessible employee fails the request.
- Use `include_terminated_user(true)` for all employees who shared a reused
  identifier. With `false`, the service selects the current employee or
  the most recent former employee.

Set `need_overtime_result` in the JSON body. Adjacent regular and overtime
shifts can share punch IDs. Keep every record in order.

Existing `record.query` and `record.query_by_query` callers can read the
same `user_task_results`, `invalid_user_ids` and `unauthorized_user_ids`
fields. The older `user_datas`, `invalid_user_id_list` and
`unauthorized_user_id_list` fields only reflect legacy responses.

## Read statistics and update views

`user_stats_data.query`, `user_stats_view.query` and `user_stats_view.update`
accept a user or tenant token. The separate `user_stats_field.query` method
still requires a tenant token. Set `user_id` to the operator whose report
settings apply and `user_ids` to the employees in the report.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::attendance::QueryUserStatsDataReqBody;

# async fn report(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let body = QueryUserStatsDataReqBody {
    stats_type: Some("month".into()),
    start_date: Some(20261201),
    end_date: Some(20261231),
    user_id: Some("E1000".into()),
    user_ids: Some(vec!["E1001".into(), "E1002".into()]),
    current_group_only: Some(false),
    ..Default::default()
};
let response = client.attendance().user_stats_data.query(&body, "employee_no", option).await?;
if let Some(data) = response.data {
    if !data.invalid_user_list.is_empty() {
        // Mark the report as incomplete before using data.user_datas.
    }
}
# Ok(())
# }
```

Both view methods return the view in `data.view`. Pass the original view ID
to `update`. The SDK encodes it as one path segment, so `v/7` becomes `v%2F7`.

## Delete archived report rows

**Compatibility change.** Both deletion methods require a tenant token.
Use an explicit tenant token or let the client obtain one. A user token
or custom `Authorization` header fails before the request is sent.

The existing `archive_rule.del_report(&body, option)` omits the
`employee_type` query parameter. To specify `employee_id` or `employee_no`,
use the same identifier type for the operator and all employees.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn delete_rows(client: &LarkClient, tenant: &RequestOption) -> Result<(), LarkError> {
let body = serde_json::json!({
    "month": "202612",
    "archive_rule_id": "1",
    "operator_id": "E1000",
    "user_ids": ["E1001"]
});
client.attendance().archive_rule
    .del_report_with_employee_type(&body, "employee_no", tenant).await?;
# Ok(())
# }
```

The SDK sends the deletion POST at most once per call, including through
`raw_request_typed` and `raw_request`. It does not follow redirects or replay
the deletion after a token rejection. After a timeout, check which rows
remain before resubmitting. A second deletion could remove reimported rows.

Raw callers declare their own token types. Use `AccessTokenType::Tenant` for
deletion. Treat returned raw bodies as private even when SDK diagnostics
are redacted.
