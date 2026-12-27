# Mail v1 user-mailbox threads

`client.mail().user_mailbox_thread` exposes the Open Platform conversation
routes for a user mailbox:

- `list` reads conversations with pagination plus optional folder, unread, and
  label filters.
- `get` reads a conversation using the documented `format` and
  `include_spam_trash` controls.
- `batch_modify` changes labels or moves conversations to a non-Trash folder.
- `batch_trash` moves conversations to Trash.

All four operations accept a user or tenant token. Supply the mailbox
address or use `me` with a user token. Both writes require
`mail:user_mailbox.message:modify`. To change only selected messages within a
conversation, use [message operations](mail-v1-messages.md#change-labels-move-messages-or-send-them-to-trash).

`BatchModifyUserMailboxThreadReqBody::thread_ids` is required. Optional label
and folder fields are omitted when `None`; use `Some(vec![])` only when the
wire contract requires an explicit empty label list. Trash is intentionally a
separate operation, matching the platform contract.

Choose each batch explicitly. Both writes make one attempt without
redirects. After a timeout, check the affected conversations before
resubmitting. Reads keep the configured retry policy.

A successful write can return an empty `data` object, omit the field or
return `null`. All three forms acknowledge the batch. Keep the original
response private.
