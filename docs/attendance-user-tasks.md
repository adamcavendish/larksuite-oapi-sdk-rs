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
