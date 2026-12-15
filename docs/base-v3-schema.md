# Base v3 schema reads

Use `client.base_v3()` to inspect a Base document before reading its records.
Supply a user or tenant access token, or let the SDK obtain a tenant token.
The SDK sets `X-App-Id` from the client configuration. Each method requests
one resource or one page. The SDK may retry a failed GET.

| Resource | Methods | Scope |
| --- | --- | --- |
| `base` | `get` | `base:app:read` |
| `base.table()` | `list`, `get` | `base:table:read` |
| `base.field()` | `list`, `get`, `search_options`, `get_button_rule` | `base:field:read` |
| `base.view` | `list`, `get`, `get_filter`, `get_sort`, `get_group`, `get_timebar`, `get_card` | `base:view:read` |

`base.get` takes a Base document token. The separate
[application mode](base-v3-apps.md) API uses `base.app.get` for BaseApp
metadata. Existing Bitable v1 calls keep their own paths and cursor pagination.

## Finding a table and its fields

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::SchemaPage;

async fn inspect(
    client: &LarkClient,
    token: &str,
    option: &RequestOption,
) -> Result<(), LarkError> {
    let base = client.base_v3();
    let page = SchemaPage::new().offset(0).limit(50);
    let tables = base.table().list(token, page, option).await?;
    let table = base.table().get(token, "Orders", option).await?;
    let fields = base.field().list(token, "Orders", page, option).await?;
    let views = base.view.list(token, "Orders", page, option).await?;
    let options = base.field().search_options(
        token, "Orders", "Status", Some("Ready"), page, option,
    ).await?;
    Ok(())
}
```

Table, field and view references accept IDs or names. Table metadata,
fields and views are separate reads, so callers can request just the data
they have permission to access. To inspect a button binding, use the
canonical `fld…` ID returned by `base.field().get` with `get_button_rule`.
An unbound button can return `bound: false` and a null target.

## Pagination and response shapes

`SchemaPage::new()` starts at offset zero. Tables and fields default to
300 results with a maximum of 300. Views default to 100 and select options
to 30, both with a maximum of 200. A limit of zero is invalid.
For the next page, advance the offset by the number of entries received.
Stop at an empty page or when the offset reaches the reported total.
A missing total stays absent. Option searches trim the keyword and omit
the `query` parameter for blank input.

Table lists accept `tables`, `items` and a single table with an ID.
Tables, fields and views prefer `id` and `name` when both key formats are
present. Missing, null or empty values fall back to the corresponding
resource keys, such as `field_id` and `field_name`. IDs are trimmed, while
names keep their original spacing.

Field and view types remain strings so new values can be read. Additional
type-specific settings are available in `extra`. Sort and group results
are ordered arrays. Filter conditions retain their JSON shape, including
tuple and object forms. To change a view, see [Base v3 views](base-v3-views.md).
For table and field changes or button bindings, see
[Base v3 tables and fields](base-v3-tables.md).
For field visibility, use the existing
[visible fields API](base-visible-fields.md).

Treat schema names, filter values and raw response bytes as private.
See [API error diagnostics](api-errors.md) for log and error handling.
