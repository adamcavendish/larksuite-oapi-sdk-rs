# Per-user bot menus

Use `client.bot_v3().bot_menu` with a tenant access token to create, read
or delete a menu visible to one user. Bot search remains available through
`client.bot_v4().bot`. The menu API defaults to an application-specific
`open_id`. Select `BotMenuUserIdType::UnionId` or `BotMenuUserIdType::UserId`
for a developer- or tenant-scoped ID.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::bot::v3::{
    BotMenu, BotMenuBehavior, BotMenuItem, BotMenuUser,
};

# async fn install(client: &LarkClient, tenant: &RequestOption) -> Result<(), LarkError> {
let menus = client.bot_v3().bot_menu;
let user = BotMenuUser::new("ou_example");
let menu = BotMenu::new(vec![BotMenuItem::submenu(
    "Tools",
    vec![BotMenuItem::actions("Start", vec![
        BotMenuBehavior::event("start").primary(true),
        BotMenuBehavior::send_message().primary(false),
    ])],
)]);
let saved = menus.set(user, &menu, tenant).await?;
let current = menus.get(user, tenant).await?;
# let _ = (saved, current);
# Ok(())
# }
```

Pass the original user ID. GET encodes it as a query parameter. POST and
DELETE send it in JSON. The optional `user_id_type` always goes in the query.
Use `menus.delete(user, tenant)` to remove just that user's menu.

GET uses the configured retries. Both writes make one attempt, including
through the raw API. The SDK does not follow redirects or replay a write
after token rejection. Read the current menu after a timeout before deciding
whether to repeat a change. Treat user IDs, links, labels, tags and event
keys as private. Decoded data and raw response bytes remain available to
callers. See [sensitive requests](api-errors.md#sensitive-requests).

## Items and actions

- A menu has at most five top-level items and 100 items total. A submenu
  can hold up to 30 second-level items or three third-level items.
- Choose either children or actions for each item. Use `BotMenuItem::actions`
  for an action list at level one or two. Use `BotMenuItem::leaf` at level
  three, where `behaviors` is a single JSON object.
- A target opens a link in the client. Supply a fallback URL of up to 30
  characters or platform-specific destinations. A message action sends the
  item's name as the user. An event action emits `application.bot.menu_v6`
  with a key of up to 20 characters.
- When combining actions, mark exactly one as primary. Clients that cannot
  handle the primary action may hide the item.
- Set `i18n_name` per locale using 2–60 characters for each translation.
  Use a library icon or an uploaded image key. Tags allow up to 20 characters.

Register `on_p2_application_bot_menu_v6` to receive clicks through the
[event dispatcher](events-and-channels.md). The typed payload preserves
the click timestamp's original unit in `Option<i64>`. It accepts a JSON
integer or a decimal string. The SDK does not convert seconds to milliseconds.
