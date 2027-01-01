# Base v3 documents and sidebar blocks

Use `client.base_v3()` to create or copy a whole Base. Both operations accept
a destination folder token and time zone. Creation leaves the default table
in place. Neither operation grants anyone access. The service may include
records in a copy unless you select `without_content()`.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::{
    CopyBaseReqBody, CreateBaseReqBody, CreateSidebarBlockReqBody,
    MoveSidebarBlockReqBody, SidebarBlockType,
};

# async fn setup(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let base = client.base_v3();
let created = base.create(&CreateBaseReqBody::new("Orders").time_zone("UTC"), option).await?;
if let Some(token) = created.data.as_ref().and_then(|info| info.token()) {
    let sidebar = base.sidebar();
    let folder = CreateSidebarBlockReqBody::new(SidebarBlockType::Folder, "Reports");
    let result = sidebar.create(token, &folder, option).await?;
    if let Some(id) = result.data.as_ref().and_then(|block| block.block_id.as_deref()) {
        let children = sidebar.list(token, Some(id), option).await?;
        sidebar.rename(token, id, "Monthly reports", option).await?;
    }

    let copy = CopyBaseReqBody::new().name("Order template").without_content();
    base.copy(token, &copy, option).await?;
}
# Ok(())
# }
```

`BaseInfo::token()` checks `base_token` and falls back to `app_token`.
For a single table, use [table copy](base-v3-tables.md) instead.
The sidebar is distinct from the `block` field for [BaseApp pages](base-v3-apps.md)
and from [dashboard components](base-v3-dashboards.md).

Use `sidebar.list(token, None, option)` to omit the parent filter. To move a
block, pass `MoveSidebarBlockReqBody::under(folder_id).after(sibling_id)`
or `MoveSidebarBlockReqBody::root()` to `sidebar.move_to`. A root move sends a
null parent. A later `before` or `after` replaces the previous position.
Deleting a block can remove its backing resource. The SDK sends one DELETE
and never walks a folder tree.

| Operation | CLI scope |
| --- | --- |
| Create or copy a Base | `base:app:create` or `base:app:copy` |
| List or create blocks | `base:block:read` or `base:block:create` |
| Move or rename a block | `base:block:update` |
| Delete a block | `base:block:delete` |

Use a user or tenant token. The SDK supplies `X-App-Id` from the client.
The list POST can retry. Each write is sent once. If a write times out,
inspect the destination before trying again. Request diagnostics mask paths
and payloads. Treat returned data and raw response bodies as sensitive.

The request shapes follow the official CLI's
[Base operations](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/base/base_ops.go)
and [block operations](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/base/base_block_ops.go).

## Roles and advanced permissions

Use `base.role().list` for summaries and `base.role().get` for the full
configuration. The CLI requires advanced permissions and a Base admin for
role management. Permission changes are explicit. Disabling advanced
permissions with `base.set_advanced_permissions(token, false, option)`
invalidates existing custom roles.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::BaseRoleConfig;

# async fn configure(client: &LarkClient, token: &str, option: &RequestOption) -> Result<(), LarkError> {
let roles = client.base_v3().role();
let reviewer = BaseRoleConfig::custom("Reviewer").permission("copy", false);
let created = roles.create(token, &reviewer, option).await?;
if let Some(id) = created.data.as_ref().and_then(|role| role.role_id.as_deref()) {
    let delta = BaseRoleConfig::custom("Reviewer").permission("download", false);
    roles.update(token, id, &delta, option).await?;
}
# Ok(())
# }
```

Create and delete apply to custom roles. Use `BaseRoleConfig::new` for
updates to editor or reader roles. Include the current name and type with
the changed rules. A PUT merges changes. Omitted maps are left out, and
explicit false values are preserved. The [CLI role schema](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/skills/lark-base/references/lark-base-role-config.md)
describes table, dashboard and document rules keyed by resource name.

Role reads use `base:role:read`. Writes use `base:role:create`,
`base:role:update` or `base:role:delete`. The advanced permission switch
uses `base:app:update`. Each write is sent once.

Only `role().delete` and `set_advanced_permissions` accept a zero-byte 2xx
response. Listing, fetching, creating and updating roles require an OpenAPI
envelope. When a 2xx response has a body, the SDK checks the outer envelope
and any [nested business result](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/base/base_role_common.go).
A nonzero inner code returns `LarkError::Api` with a redacted message, even
on HTTP 200.

## Record attachments

Use `record.get_attachments` with 1–10 distinct record IDs. The result maps
each record ID to its attachment fields. Each field contains an ordered list
of files. To download a file, pass its token and optional `extra_info` to
the Drive media download API. Treat both values as sensitive.

Use a resolved attachment field ID (`fld…`) to change one cell. Each call
accepts 1–50 distinct file tokens. Obtain tokens from Drive media uploads
using `bitable_file` and the Base token as the parent node.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::{AttachmentCell, AttachmentToAppend};

# async fn attach(client: &LarkClient, token: &str, file_token: &str, option: &RequestOption) -> Result<(), LarkError> {
let records = client.base_v3().record;
let cell = AttachmentCell::new("rec_order", "fld_receipts");
let receipt = AttachmentToAppend::new(file_token).image_size(640, 480);
records.append_attachments(token, "tbl_orders", cell, &[receipt], option).await?;
let updated = records.get_attachments(token, "tbl_orders", &["rec_order"], option).await?;
# Ok(())
# }
```

`remove_attachments` accepts a slice of file tokens and removes them from
the selected cell. The SDK never transfers or deletes Drive files as part
of these calls. The [CLI attachment workflow](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/base/record_upload_attachment.go)
also looks up field IDs and transfers media. These are separate SDK calls.

## Record and form share tokens

Pass the token from a record link to `record.get_share_meta`. This returns
the Base, table and record identifiers without fetching the record itself.

For a form link, use `form.get_by_share_token` to inspect the questions.
Check each title, type, required flag and visibility filter. Submit answers
only for visible questions. The caller evaluates filters and chooses answers.
The example assumes a visible numeric question named `Rating`.

```rust,no_run
# use larksuite_oapi_sdk_rs::{JsonValue, LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::base::v3::RecordFields;

# async fn answer(client: &LarkClient, share_token: &str, option: &RequestOption) -> Result<(), LarkError> {
let form = client.base_v3().form;
let detail = form.get_by_share_token(share_token, option).await?;
let answers = RecordFields::from([("Rating".into(), JsonValue::from_serializable(5)?)]);
let submitted = form.submit(share_token, &answers, option).await?;
let record_id = submitted.data.and_then(|data| data.record_id);
# Ok(())
# }
```

For a file answer, the [CLI form workflow](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/base/base_form_submit.go)
uploads media with parent type `bitable_tmp_point`, the form's `base_token`
as parent node and `{"share_token":"…"}` as the JSON `extra` parameter.
Include the uploaded file descriptors in the answer array for that title.
The SDK sends the answer map as `content` and never opens local paths.

Record attachment reads use `base:record:read` and writes use
`base:record:update`. Form detail and submission use `base:form:read` and
`base:form:update`. Media transfer requires separate Drive permissions.
All six calls use user or tenant credentials. Metadata and detail reads
can retry. Attachment writes and form submissions use one attempt.
