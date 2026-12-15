# Base v3 views

Use `client.base_v3().view` to create, rename, configure or delete a view of
an existing table. Views share the table's underlying records. Use the
[form API](base-v3-forms.md) for forms.

The eight writes below require `base:view:write_only`. Pass a user or tenant
access token, or let the SDK obtain a tenant token. The SDK sends the
configured `X-App-Id`. Table and view references accept IDs or names.
Use IDs when names are ambiguous or may change.

## Create and configure a view

`create` takes one view at a time. Omitting the type lets Base create a grid.
Use the returned ID for follow-up changes. Each call is independent, so a
failed configuration change can leave a newly created view in place.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::{
    CreateViewReqBody, SetViewGroupReqBody, SetViewSortReqBody, ViewOrderRule, ViewType,
};

async fn board(client: &LarkClient, base: &str, option: &RequestOption) -> Result<(), LarkError> {
    let views = client.base_v3().view;
    let body = CreateViewReqBody::new("By status").view_type(ViewType::Kanban);
    let created = views.create(base, "Tasks", &body, option).await?;
    if let Some(id) = created.data.and_then(|view| view.id) {
        let group = SetViewGroupReqBody::new([ViewOrderRule::new("Status", false)]);
        let sort = SetViewSortReqBody::new([ViewOrderRule::new("Due", false)]);
        views.set_group(base, "Tasks", &id, &group, option).await?;
        views.set_sort(base, "Tasks", &id, &sort, option).await?;
    }
    Ok(())
}
```

`rename` takes the new name as a string. `delete` removes the specified
view and leaves the records intact. To inspect an existing view, use
[the schema reads](base-v3-schema.md) with `base:view:read`.

## Replace settings

Read the current settings first if you need to keep existing rules.
The SDK sends the supplied configuration without fetching or merging it.
Base checks whether the fields and settings are compatible with the target view.

| Method | Supported views | Input |
| --- | --- | --- |
| `set_filter` | All five types | Conditions combined with AND by default or explicit OR |
| `set_sort` | Grid, kanban, gallery, Gantt | Up to 10 keys in priority order |
| `set_group` | Grid, kanban, Gantt | Up to 3 levels in priority order |
| `set_timebar` | Calendar, Gantt | Start date, end date and title field references |
| `set_card` | Gallery, kanban | An attachment field for the cover |

Filter conditions use two-element tuples for `empty` and `non_empty`, and
three-element tuples for comparisons. Match the value's JSON type to the
field, for example an array of select options or a Boolean for a checkbox.
Read responses can also contain object-shaped conditions. Construct the
write tuples explicitly when replacing them.

```rust,no_run
use larksuite_oapi_sdk_rs::{JsonValue, LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::{
    SetViewFilterReqBody, ViewFilterCondition, ViewFilterLogic,
};

async fn triage(client: &LarkClient, base: &str, option: &RequestOption) -> Result<(), LarkError> {
    let filter = SetViewFilterReqBody::new([
        ViewFilterCondition::new("Status", "intersects", JsonValue::from_serializable(["Todo"])?),
        ViewFilterCondition::empty("Owner"),
    ]).logic(ViewFilterLogic::Or);
    client.base_v3().view.set_filter(base, "Tasks", "Triage", &filter, option).await?;
    Ok(())
}
```

Pass an empty list to `SetViewFilterReqBody::new([])`,
`SetViewSortReqBody::new([])` or `SetViewGroupReqBody::new([])` to clear
that configuration. Sort and group requests wrap the list in `sort_config`
or `group_config`. Responses contain the ordered list directly.
`SetViewCardReqBody::clear()` sends `{"cover_field":null}`.

## Retries and privacy

Each of these eight typed writes makes one attempt, including on timeouts,
redirects and token rejection. Check the result before resubmitting a write
with an uncertain outcome. The existing [visible fields](base-visible-fields.md)
methods keep their own retry and error handling.

[SDK diagnostics](api-errors.md) mask paths and omit bodies for these eight
routes, including raw requests. Treat returned data and raw bytes as private.
