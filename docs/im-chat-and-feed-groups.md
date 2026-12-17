# IM chats and feed groups

Use `client.im()` for chat and message resources. The nickname, notification
and feed group methods operate on the user identified by
`RequestOption::user_access_token`. Pass raw IDs and let the SDK encode
path segments. These JSON methods reject custom `Authorization` headers
and file download mode.

## Listing users and bots in a chat

Use `chat_members.list` with a user or tenant token and `im:chat.members:read`.
The caller must belong to the chat. Each call returns one page. The default
query requests all member types, open IDs and a page size of 20. Use
`member_types([ChatMemberType::Bot])` for bots alone.

Process both arrays on every page. A page with no users can still contain
bots. The server can cap either list and report `truncations` only on the
last page, even when `has_more` is false. Further requests cannot recover
the withheld members. The totals can therefore exceed the counts you read.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::im::{ChatMemberType, ListChatMembersQuery};

# async fn list(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let members = client.im().chat_members;
let query = ListChatMembersQuery::new("oc_example")
    .member_types([ChatMemberType::User, ChatMemberType::Bot]);
let mut cursor = None;
loop {
    let page = PageQuery::new().page_size(50).page_token(cursor.as_deref());
    let response = members.list(&query.page(page), option).await?;
    let Some(data) = response.data else { break };
    let users = data.users.as_deref().unwrap_or_default();
    let bots = data.bots.as_deref().unwrap_or_default();
    println!("Page contained {} users and {} bots", users.len(), bots.len());
    for cap in data.truncations.as_deref().unwrap_or_default() {
        eprintln!("Incomplete list for {:?} (limit {:?})", cap.member_type, cap.limit);
    }
    let Some(next) = data.next_page_token() else { break };
    if Some(next) == cursor.as_deref() {
        eprintln!("Incomplete list because the cursor stalled");
        break;
    }
    cursor = Some(next.to_owned());
}
# Ok(())
# }
```

## Looking up bots and shared folders

Both reads accept a user or tenant token, including an SDK-managed tenant token.

| Method | Example scope | Result |
| --- | --- | --- |
| `chat_members.bots(chat_id, option)` | `im:chat.members:read` | Bot open IDs and names for a chat the caller belongs to |
| `file.folder(file_key, source, recursive, option)` | `im:message.history:readonly` | Child files and folders, optionally including nested children |

For a message attachment use `MessageFolderSource::Message(message_id)`.
For a shared link use `MessageFolderSource::MessageLink(link_token)`.
Pass `Some(true)` to expand the tree or `Some(false)` for one level.
Counts and sizes arrive as strings. The reported `all_count` can exceed
the number of returned entries.

## Personal settings

Use `chat.get_nickname` with `im:chat.nickname:read`. An empty nickname
means the user has no nickname in this chat. With `im:chat.nickname:write`,
use `update_nickname` for a name of 1–300 UTF-8 bytes and `delete_nickname`
to clear it.

Use `chat.batch_query_user_settings` and `chat.batch_update_user_settings`
with `im:chat.user_setting:read` and `im:chat.user_setting:write` respectively.
Send up to ten chats per call. Match results by `chat_id` and inspect
`invalid_ids` for individual failures. The service keeps the first update
for each duplicate chat ID.

`ChatUserSettingUpdate::new(chat_id).is_muted(false)` restores ordinary
notifications while preserving the user's @all preference. Set
`is_mute_at_all` separately when changing that preference.

## Feed groups

Use `client.im().feed_groups()` with `im:feed_group_v1:read` for reads and
`im:feed_group_v1:write` for writes. Group IDs identify personal labels.
Feed IDs identify chats in those groups.

| Goal | Method | What to check |
| --- | --- | --- |
| Discover groups or chats | `list`, `list_item` | Process both live and deleted entries on every page |
| Look up known IDs | `batch_query`, `batch_query_item` | Check `deleted_groups` or `deleted_items` for soft deletes |
| Create a group | `create` | Save the returned `group_id` |
| Rename a group or replace its rules | `update` | Omitted rules stay intact. Passing `.rules(&[])` clears them |
| Manage a normal group's chats | `batch_add_item`, `batch_remove_item` | Check `failed_items` for each rejected chat |
| Delete a group | `delete` | Supply the group ID |

Use `CreateFeedGroup::normal` for explicit membership or
`CreateFeedGroup::rule` for automatic membership. For a rule matching
a user, specify the corresponding `user_id_type` when creating, updating
or querying the group. Updates replace the entire rule list. To change one
rule, edit the returned rules in place and pass the full list to
`UpdateFeedGroup::rules`. This preserves unknown fields on rules, conditions
and individual predicates.

Both lists take a `FeedGroupListQuery` with optional Unix millisecond
time bounds. The default page size is 50. Pass `next_page_token()` back
unchanged with the same filters. A page can contain only deleted entries.
The SDK handles the different first-page cursor requirements and returns
chat IDs without making a second request for chat names.

Each write is sent once. After a timeout, read the affected settings,
groups or memberships before deciding whether to retry. For a partially
successful batch, examine the failed entries before submitting changes again.
