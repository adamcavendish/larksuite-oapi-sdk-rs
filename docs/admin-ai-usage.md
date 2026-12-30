# Read tenant AI usage

Use an explicit or managed tenant token with the
[Admin AI usage log endpoint](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/admin/v1/model.go#L12636-L12663).
Supply inclusive Unix **seconds**. The service checks that the start falls in
the preceding 90 days. Identical bounds query a single instant. Each record's
`time` uses **milliseconds** and `used_quota` can be fractional.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::admin::AiUsageLogQuery;

# async fn usage(client: &LarkClient, option: &RequestOption, start: i64, end: i64) -> Result<(), LarkError> {
let logs = client.admin().ai_usage_log;
let query = AiUsageLogQuery::new(start, end).locale("en-US").page_size(200);
let first = logs.query_list(&query, option).await?;
if let Some(page) = first.data {
    // Process the current page before advancing its cursor.
    if page.has_more == Some(true) {
        if let Some(cursor) = page.page_token {
            let second = logs.query_list(&query.page_token(cursor), option).await?;
#           let _ = second;
        }
    }
}
# Ok(())
# }
```

The SDK sends pagination and locale in the JSON body. Preserve the original
cursor and use the same filters for the next request. Omit page size for
100 entries (maximum 500) and locale for `zh-CN`. The other supported locales
are `en-US` and `ja-JP`. Treat IDs, notes, cursors and raw responses as private.
