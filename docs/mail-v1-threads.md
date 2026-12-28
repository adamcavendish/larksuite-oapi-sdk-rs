# Mail v1 user-mailbox threads

Use `client.mail().user_mailbox_thread` to work with whole conversations.
To change selected messages within a conversation, use
[message operations](mail-v1-messages.md#change-labels-move-messages-or-send-them-to-trash).

All operations accept a user or tenant token. Supply the mailbox address
or use `me` with a user token. Writes require `mail:user_mailbox.message:modify`.

- `list` reads conversations with pagination and optional folder, unread and
  label filters.
- `get` reads a conversation with `format` and `include_spam_trash` controls.

## Change one conversation

Pass the original thread ID from a message or thread lookup. The SDK encodes
it as one path segment. Use `modify` to change labels, move the conversation
to a folder or do both in one request.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::mail::MailMessageChanges;

# async fn archive(client: &LarkClient, thread_id: &str, user: &RequestOption) -> Result<(), LarkError> {
let threads = client.mail().user_mailbox_thread;
let changes = MailMessageChanges::new()
    .remove_label_ids(&["UNREAD"])
    .add_folder("ARCHIVED");
threads.modify("me", thread_id, &changes, user).await?;
# Ok(())
# }
```

Supply at least one change. Empty label slices are omitted. A label cannot
appear in both sets. To move a conversation to Trash, call
`threads.trash("me", thread_id, user).await?`. This does not permanently
delete the conversation.

## Change a batch

Choose each batch explicitly. Use `batch_modify` to change labels or move
conversations to a folder and `batch_trash` to move them to Trash.
`BatchModifyUserMailboxThreadReqBody::thread_ids` is required. Optional label
and folder fields are omitted when `None`. Use `Some(vec![])` only when the
wire contract requires an explicit empty label list.

## Write outcomes

All four writes make one attempt without redirects. After a timeout, check
the affected conversations before resubmitting. Reads keep the configured
retry policy.

A successful write can return an empty `data` object, omit the field or
return `null`. All three forms acknowledge the request. Keep the original
response private.
