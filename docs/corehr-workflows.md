# CoreHR v2 workflows

Use `client.corehr_v2()` with the permissions for each operation. The
[Go resources](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/corehr/v2/resource.go)
and [models](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/corehr/v2/model.go)
define the following operations.

| Resource | Token | Behavior |
| --- | --- | --- |
| `onboarding_flow.list` | Tenant | Returns `flow_list` with IDs and localized names. Supports page size and token, but the response defines no cursor. |
| `pre_hire.add_or_remove_approver` | Tenant | Changes the approvers for one onboarding task. Check `data.success` even after a successful request. |
| `severance_pay.query` | Tenant | Reads one page, up to 100 applications. The total is a string. |
| `severance_pay.submit` | Tenant | Starts an application. Amounts and coefficients are decimal strings. |
| `severance_pay.edit` | Tenant | Updates named fields. CoreHR returns the updated fields under `data.data`. |
| `severance_pay.revoke` | Tenant | Withdraws an application. An omitted or empty reason preserves the existing reason. |
| `department.search` | Tenant or user | Returns `total_count` and `reject_export` when supplied. Respect export restrictions. |
| `probation.search` | Tenant or user | Searches probation records, up to 100 per page. |

Use `search_by_query` on departments or probation to set pagination and ID
formats separately from the JSON body. Omitting ID formats uses the platform
defaults. Onboarding and severance writes are single attempts, including
through the raw APIs. Check the current state before manually retrying an
ambiguous failure. Treat raw responses, compensation data, cursors and event
payloads as confidential.

## Query severance applications

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::corehr::v2::{CorehrIdTypes, QuerySeverancePayV2ReqBody};

# async fn query(client: &LarkClient, tenant: &RequestOption) -> Result<(), Box<dyn std::error::Error>> {
let mut filters = QuerySeverancePayV2ReqBody::default();
filters.statuses = vec!["approved".into()];
let mut applications = client.corehr_v2().severance_pay.query_by_iterator(
    &filters, PageQuery::new().page_size(20), CorehrIdTypes::default(), tenant,
).limit(50);
while let Some(application) = applications.next().await? {
    let id = application.severance_pay_id;
    // Process the application in an authorized system.
#   let _ = id;
}
# Ok(())
# }
```

The iterator fetches pages lazily and keeps filters and ID formats unchanged.
The limit counts applications across pages. To resume a whole page, pass
the exact next cursor via `PageQuery::page_token`.

## Onboarding and severance events

Register typed handlers on `EventDispatcher`. The pre-hire update uses
`prehire_id`. The approver endpoint uses `pre_hire_id` in the path.
Both severance events carry a string `target_user_id`.

| Handler | Payload field |
| --- | --- |
| `on_p2_corehr_pre_hire_updated_v2` | `field_changes` lists changed fields. |
| `on_p2_corehr_severance_pay_calculate_status_update_v2` | `calculate_status` tracks calculation progress. |
| `on_p2_corehr_severance_pay_status_update_v2` | `status` tracks the approval decision. |
