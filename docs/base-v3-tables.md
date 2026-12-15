# Base v3 tables and fields

Use `client.base_v3().table()` to create, copy, rename or delete a table. Use
`client.base_v3().field()` to create, replace or delete individual fields
and to manage a button's workflow binding. Supply a user or tenant access
token, or let the SDK obtain a tenant token. The SDK sets `X-App-Id` from
the client configuration.

## Create a table and bind a button

The SDK requires at least one initial field. Order matters because the
first field is the primary field. Table creation sends one POST. The result
contains table metadata in `data.table` and any inline fields in `data.fields`.
Create additional [views](base-v3-views.md) separately.

```rust,no_run
use larksuite_oapi_sdk_rs::{JsonValue, LarkClient, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::{
    CreateTableReqBody, FieldDefinition, FieldOptionDefinition,
};

async fn create_tasks(
    client: &LarkClient,
    token: &str,
    workflow_id: &str,
    option: &RequestOption,
) -> Result<(), Box<dyn std::error::Error>> {
    let base = client.base_v3();
    let status = FieldDefinition::new("Status", "select")
        .multiple(false)
        .options([
            FieldOptionDefinition::new("Todo"),
            FieldOptionDefinition::new("Done").hue("Green").lightness("Light"),
        ])
        .default_value(JsonValue::from_serializable(["Todo"])?);
    let body = CreateTableReqBody::new("Tasks", [
        FieldDefinition::new("Title", "text"),
        status,
        FieldDefinition::button("Run", "Start"),
    ]);
    let created = base.table().create(token, &body, option).await?;
    let table_id = created.data.and_then(|data| data.table.id)
        .ok_or("missing table ID")?;
    let fields = base.field();
    let button = fields.get(token, &table_id, "Run", option).await?;
    let field_id = button.data.and_then(|field| field.id)
        .ok_or("missing field ID")?;
    fields.bind_button_rule(token, &table_id, &field_id, workflow_id, option).await?;
    Ok(())
}
```

Pass the canonical `fld…` ID and a public `wkf…` ID from the
[workflow API](base-v3-workflows.md). Binding leaves the workflow's enabled
state unchanged. To remove the binding, call `unbind_button_rule` with the
same field ID. Only this method sends an empty `workflow_id`. Both the field
and the workflow survive. Use `get_button_rule` to check the result.

## Copy a table within the same Base

`CopyTableReqBody::new("Template")` copies only the schema. Choose
`TableCopyRange::All` to include records. Both submission and status lookup
use `base:table:create`. Use the same identity for both calls.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::{
    CopyTableReqBody, TableCopyRange, TableCopyState,
};

async fn archive(
    client: &LarkClient,
    token: &str,
    option: &RequestOption,
) -> Result<(String, Option<String>), Box<dyn std::error::Error>> {
    let tables = client.base_v3().table();
    let body = CopyTableReqBody::new("Archive").range(TableCopyRange::All);
    let result = tables.copy(token, "Tasks", &body, option).await?;
    let data = result.data.ok_or("missing copy result")?;
    let id = data.table.id.ok_or("missing destination ID")?;
    let pending = match data.state {
        TableCopyState::Success => None,
        _ => data.task_id,
    };
    Ok((id, pending))
}
```

Check the state before scheduling a follow-up. Even a copy with records
can succeed immediately without a task ID. For `Init` or `Process`, save
the task ID and call `tables.get_copy_status(token, &task_id, option).await?`
later. This returns the destination `table_id` and current `state`. The
opaque task ID goes in the JSON body and can be up to 1,024 bytes.

The SDK submits the copy once. A status lookup uses POST with normal read
retries. Your application controls the polling interval and deadline.
If a lookup fails, retain the original task ID. Resubmitting the copy
could create another table. A platform task failure such as `800070111`
is returned as `LarkError::Api`.

## Change an existing table

- `table().rename` sends the new name in a PATCH. Table and field references
  accept names or IDs except for button rules, which require field IDs.
  Prefer stable IDs for changes, especially deletes.
- `field().create` takes one `FieldDefinition` per request. Use `setting` for
  type-specific properties such as `style` or `expression`. They appear at
  the top level alongside `name` and `type`.
- `field().update` replaces the writable definition with a PUT. Read the
  [current field](base-v3-schema.md) and include every writable setting to
  retain. The SDK does no implicit read or merge. Changing the field type
  or auto-number rules can alter existing values. Read the result back
  before relying on a conversion.
- Omitting `default_value` leaves it out of the request. To clear a default
  on a supported field, pass `.clear_default_value()` to send
  JSON null. Static select defaults use an array of names even for single
  selection. Use up to 10,000 static options. A dynamic select takes
  `dynamic_options_source` at creation and has no static options or default.
- `field().delete` removes the field and its values. `table().delete` removes
  the entire table and its data.

## Permissions, retries and privacy

The official CLI requests `base:table:create` along with field read, create,
update and view write permissions for its table creation command, which
also supports creating views. Rename and delete use `base:table:update`
and `base:table:delete`. Field writes use `base:field:create`,
`base:field:update` and `base:field:delete` respectively. The button example
uses `base:field:read` for lookup and `base:field:update` for binding.

Each typed write makes one attempt, including on redirects, timeouts and
token rejection. If a later step fails, earlier changes can remain in place.
Inspect the current state before resubmitting a write.
[SDK diagnostics](api-errors.md) mask paths and omit bodies for these routes,
including raw requests. Keep returned data and raw bytes private.
