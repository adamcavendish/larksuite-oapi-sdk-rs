# Base v3 records

Use `client.base_v3().record` with a Base document token and a table ID or name.
Supply a user or tenant access token in `RequestOption`, or let the SDK obtain
a tenant token. The SDK sets `X-App-Id` from the client configuration.
Use [schema reads](base-v3-schema.md) to find field names and types.
See [record attachments](base-v3-management.md#record-attachments) and
[record share tokens](base-v3-management.md#record-and-form-share-tokens) for file and link operations.

## Finding records

- `list` reads records with offset pagination and optional field, view, filter,
  and sort parameters.
- `search` accepts the upstream JSON request body unchanged. This keeps search
  filters, projections, sorting, and offset pagination forward-compatible while
  the endpoint's schema remains CLI-owned.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::ListRecordQuery;

# async fn example() -> Result<(), Box<dyn std::error::Error>> {
let client = LarkClient::builder("APP_ID", "APP_SECRET").build()?;
let option = RequestOption {
    user_access_token: Some("USER_ACCESS_TOKEN".into()),
    ..RequestOption::default()
};
let response = client.base_v3().record.list(
    &ListRecordQuery::new("bascn...", "tbl...").offset(0).limit(100),
    &option,
).await?;
assert!(response.success());
# Ok(())
# }
```

`filter` and `sort` on `ListRecordQuery` are JSON-encoded query strings. Put
the corresponding structured values directly in the `search` request body.
See [`examples/base_v3_record_read.rs`](../examples/base_v3_record_read.rs) for
a runnable, read-only list example.

## Reading selected records and history

Use `batch_get` with `base:record:read` for 1–200 known IDs, including a
single ID. Optionally project 1–100 fields. The SDK trims each selector
and rejects blank or duplicate entries. For each row of `data`, use the
returned `record_id_list` and `fields` to identify the record and columns.
The service can omit requested records or fields. Inspect `record_not_found`
and `ignored_fields` before using the results.

`list_history` requires `base:history:read` and reads one record at a time.
The first request omits `max_version`. Pages default to 30 entries and
accept 1–50. The `next_max_version()` helper returns a positive cursor only
when `has_more` is true. Timestamps use Unix seconds. In a field change,
an absent `before` or `after` is `None`, while a cleared cell can have a
present JSON null.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::{BatchGetRecordReqBody, ListRecordHistoryQuery};

async fn inspect(client: &LarkClient, token: &str, option: &RequestOption) -> Result<(), LarkError> {
    let records = client.base_v3().record;
    let selection = BatchGetRecordReqBody::new(["rec_a", "rec_b"]).select_fields(["Status"]);
    let response = records.batch_get(token, "Orders", &selection, option).await?;
    if let Some(rows) = response.data {
        println!("{} records missing", rows.record_not_found.unwrap_or_default().len());
        println!("{} fields ignored", rows.ignored_fields.unwrap_or_default().len());
    }
    let query = ListRecordHistoryQuery::new(token, "Orders", "rec_a");
    let page = records.list_history(&query, option).await?;
    if let Some(version) = page.data.and_then(|data| data.next_max_version()) {
        let _next = records.list_history(&query.max_version(version), option).await?;
    }
    Ok(())
}
```

## Writing records

Use a `RecordFields` map for each row. Keys are field names or IDs. Cell
values retain their JSON types, including arrays for select and link fields.
Omit fields you want to leave unchanged. Use JSON null to clear a cell
where the field type allows it. The SDK sends the map directly for single
record writes, without a Bitable v1 `fields` wrapper.

| Method | Input | Scope |
| --- | --- | --- |
| `create` | One field map | `base:record:create` |
| `update` | Record ID and a partial field map | `base:record:update` |
| `batch_create` | `BatchCreateRecordReqBody` with ordered rows | `base:record:create` |
| `batch_update` | `BatchUpdateRecordReqBody` mapping record IDs to patches | `base:record:update` |
| `batch_delete` | `BatchDeleteRecordReqBody` with distinct IDs | `base:record:delete` |

```rust,no_run
use larksuite_oapi_sdk_rs::{JsonValue, LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::{BatchUpdateRecordReqBody, RecordFields};

async fn mark_done(client: &LarkClient, token: &str, option: &RequestOption) -> Result<(), LarkError> {
    let patch = RecordFields::from([
        ("Status".into(), JsonValue::from_serializable(["Done"])?),
        ("Needs review".into(), JsonValue::from_serializable(false)?),
    ]);
    let body = BatchUpdateRecordReqBody::new([("rec_a".into(), patch)].into());
    let result = client.base_v3().record.batch_update(token, "Orders", &body, option).await?;
    if let Some(ignored) = result.data.and_then(|data| data.ignored_fields) {
        println!("{} fields ignored", ignored.len());
    }
    Ok(())
}
```

Each batch contains 1–200 records. The SDK sends each write once without
splitting it, following redirects or retrying on token rejection. Check the
outcome before resubmitting a write after a timeout. A successful batch
update can return an empty object or only `ignored_fields`. It does not
confirm that each ID exists. Use `batch_get` for an explicit readback.
Use `batch_delete` even for one ID.

Treat rows and history as private. SDK diagnostics redact the seven
selection, history and write routes above, including raw requests.
Existing list, search and share-link diagnostics are unchanged.
See [API error diagnostics](api-errors.md).

## Maintainer live verification

The ignored live test only lists and searches records; it does not create,
update, or delete data. It requires a Base table that the chosen user token can
read. Set:

- `FEISHU_BASE_V3_RECORD_LIVE=1`
- `FEISHU_APP_ID`, `FEISHU_APP_SECRET`, and `FEISHU_BASE_V3_USER_ACCESS_TOKEN`
- `FEISHU_BASE_V3_BASE_TOKEN` and `FEISHU_BASE_V3_TABLE_ID`
- optional `FEISHU_BASE_V3_SEARCH_BODY`, a JSON object. The default is a
  minimal `{"offset":0,"limit":1}` body.

Run:

```bash
cargo test --test base_v3_record_live feishu_base_v3_record_live_read -- --ignored --exact
```
