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
uses `base:app:update`. Each write is sent once. The SDK checks the outer
response and the [nested business result](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/base/base_role_common.go)
even on a successful HTTP response. A nonzero inner code returns
`LarkError::Api` with a redacted message.
