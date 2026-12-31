# Send and read Mail messages

Use `client.mail().user_mailbox_message` for individual messages. For
conversations, see [mailbox threads](mail-v1-threads.md). To review a
message before sending or schedule it for later, use [Mail drafts](mail-v1-drafts.md).

Listing, getting and batch reading accept user or tenant tokens. Supply a
mailbox address for tenant access. With a user token, `me` selects the user's
primary mailbox. Search requires a user token. All four reads use
`mail:user_mailbox.message:readonly` and the configured request retry policy.
For message details also check the `mail:user_mailbox.message.subject:read`,
`mail:user_mailbox.message.address:read` and `mail:user_mailbox.message.body:read`
scopes. Handle missing fields even when requesting a full message.

Set `BatchGetUserMailboxMessageReqBody::new(ids).include_applink(true)`
to request a shortcut to each message. Read `Message.applink` on the
batch result and `MailSearchMeta.app_link` on search results. The wire
names differ. To set an outgoing EML message ID, populate
`SendUserMailboxMessageReqBody.headers` with a `MailHeader`. This field
does not set HTTP headers.

For mailbox profiles, signatures, templates, label changes and message
lists within a thread, see the [Mail method index](typed-service-operations.md#mailv1).

## Send once and check delivery

Use a user token with `mail:user_mailbox.message:send` for sending and
`mail:user_mailbox.message:readonly` for delivery status. Serialize sends
for each user. If you supply a raw EML message, encode it with Base64URL
before setting `raw`. Pass the original mailbox and message IDs without
URL encoding.

A successful send means Mail accepted the message. Save the returned
`message_id` before checking delivery so you can repeat the lookup
independently if it fails.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::mail::SendUserMailboxMessageReqBody;

# async fn send(client: &LarkClient, body: &SendUserMailboxMessageReqBody, user: &RequestOption) -> Result<(), LarkError> {
let messages = client.mail().user_mailbox_message;
let sent = messages.send("me", body, user).await?;
let id = sent.data.and_then(|data| data.message_id);
if let Some(id) = id.filter(|id| !id.trim().is_empty()) {
    // Persist the ID before starting the separate read.
    let snapshot = messages.send_status("me", &id, user).await?;
    if let Some(details) = snapshot.data.and_then(|data| data.details) {
        for detail in details {
            let delivered = detail.status == Some(4);
#           let _ = (detail.recipient, delivered);
        }
    }
}
# Ok(())
# }
```

The SDK forwards `dedupe_key` when supplied. With or without a key,
`send` makes at most one submission and follows no redirects. A timeout
can occur after acceptance. Check the mailbox before resubmitting if the
outcome is uncertain or the ID is missing.

Each `send_status` call uses the configured GET retry policy. The SDK
does not poll. Results preserve recipient order and optional update times
in Unix seconds. Status codes are 0 (unknown), 1 (delivering), 2 (retrying),
3 (bounced), 4 (delivered), 5 (awaiting approval) and 6 (rejected).
Treat missing details and unfamiliar codes as inconclusive.

## Mailbox folders and labels

Use `client.mail().user_mailbox_folder` to list, get, create, update or delete
folders. Pass the mailbox address and folder ID without URL encoding.
Each value becomes one path segment. A tenant token requires an explicit
address. With a user token you can also use `me`. Blank IDs and the path
segments `.` and `..` are rejected before token lookup.

Use `user_mailbox_folder.get` with `mail:user_mailbox.folder:read` or
`mail:user_mailbox.folder:write` to read the parent ID, type and unread message
and thread counts. Use `user_mailbox_label.list` and `user_mailbox_label.get`
with `mail:user_mailbox.message:readonly` or `mail:user_mailbox.message:modify`
to read label names, colors and unread message counts. The label list has
no pagination. Both resources accept user and tenant tokens and retain
standard GET retries. The three reads remain available through the bridge.

For the folder `list`, pass `None` to omit `folder_type`, `Some(1)` for system folders or
`Some(2)` for user folders. Listing, updating and deleting keep the configured
retry policy.

Folder and label creation each send one POST. This applies to folder
`create`, label creation through the [Go compatibility bridge](go-compatibility.md)
and raw calls to either endpoint. The SDK does not resubmit the request
after a timeout, redirect or token rejection. Check whether the folder or
label already exists before trying again.

## Allowed and blocked senders

Use a user token and `me` or the mailbox address. Each `batch_create` or
`batch_remove` accepts 1–100 entries and makes a single attempt. A successful
response can contain individual failures, for example a conflict with the
opposite list. Check `failed_items` on both operations. If the outcome is
unclear, read the list before submitting another batch.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::mail::UserSenderItem;

# async fn senders(client: &LarkClient, user: &RequestOption) -> Result<(), LarkError> {
let blocked = client.mail().user_mailbox_blocked_sender;
let rules = [
    UserSenderItem::address("offers@example.com"),
    UserSenderItem::domain("news.example.org"),
];
if let Some(batch) = blocked.batch_create("me", &rules, user).await?.data {
    for failure in batch.failed_items {
        // Reconcile the original sender and reason before taking action.
#       let _ = (failure.sender, failure.reason_code);
    }
}

let mut matches = blocked.list_by_iterator("me", Some("offers"), PageQuery::new(), user);
while let Some(entry) = matches.next().await? {
#   let _ = entry.sender;
}
# Ok(())
# }
```

Use `user_mailbox_allow_sender` for the same operations on allowed senders.
Pass plain addresses or domains to `batch_remove`. For one page, `list` takes
the same arguments as `list_by_iterator`. Results are newest first. An omitted
or empty prefix matches all entries. Set a page size of 1–100 (default 20)
and pass the original continuation token to resume. GET retries apply.

## Automatic replies

Use `user_mailbox_setting` with a user token. Call `get_auto_reply` to inspect
the current HTML, summary, inline images and last update. Enabling requires
nonblank HTML. Unset fields stay out of the update. Use Unix milliseconds for
the start and end, and a UTC offset in seconds. The SDK encodes these three
numbers as strings.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::mail::MailAutoReplyUpdate;

# async fn reply(client: &LarkClient, user: &RequestOption) -> Result<(), LarkError> {
let settings = client.mail().user_mailbox_setting;
let update = MailAutoReplyUpdate::new(true)
    .content_html("<p>I am away from the office.</p>")
    .start_time(0) // effective immediately
    .end_time(0)   // no end time
    .only_send_to_tenant(true);
let saved = settings.update_auto_reply("me", &update, user).await?;
# let _ = saved;
# Ok(())
# }
```

Pass `MailAutoReplyUpdate::new(false)` to disable replies. Each update makes
one PUT attempt without following redirects. Check the current settings after
a timeout. For inline images, pass 1–20 original `file_key` values to
`download_url_auto_reply_image`. Inspect both `download_urls` and
`failed_reasons`. The SDK returns the sensitive links without fetching
their contents. Both GET operations use the configured retry policy.

## Change labels, move messages or send them to Trash

Use `client.mail().user_mailbox_message` with `mail:user_mailbox.message:modify`.
A user token accepts `me` or a mailbox address. With a tenant token, supply
the address. Pass original message IDs from a list, search or received event.
For changes covering a whole conversation, use [thread operations](mail-v1-threads.md).

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::mail::MailMessageChanges;

# async fn organize(client: &LarkClient, user: &RequestOption, id: &str, batch: &[&str]) -> Result<(), LarkError> {
let messages = client.mail().user_mailbox_message;
// Decline an outstanding read receipt request without sending a receipt.
let decline = MailMessageChanges::new().remove_label_ids(&["READ_RECEIPT_REQUEST"]);
messages.modify("me", id, &decline, user).await?;

// Mark the selected messages as read, flag them and archive them in one call.
let archive = MailMessageChanges::new()
    .remove_label_ids(&["UNREAD"])
    .add_label_ids(&["FLAGGED"])
    .add_folder("ARCHIVED");
messages.batch_modify("me", batch, &archive, user).await?;
# Ok(())
# }
```

Supply a folder ID or at least one label change. Empty label slices are
omitted. A label cannot appear in both sets. To move messages to Trash,
call `trash(mailbox, message_id, option)` or
`batch_trash(mailbox, message_ids, option)`. Both move mail to the deleted
items folder without permanently deleting it.

Each batch call takes a nonempty slice and submits it as one request.
The SDK does not split batches or perform extra label and folder lookups.
All four writes make one attempt without redirects. After a timeout, check
the affected messages before deciding whether to submit another change.
A successful response acknowledges the request without individual results.

## Recall a delivered message

Use `client.mail().user_mailbox_sent_message` with a user or tenant token.
Pass the actual mailbox address for a tenant token. A user token also
allows `me`. Recall requires `mail:user_mailbox.message:modify` and progress
queries require `mail:user_mailbox.message:readonly`.

Save the business `message_id` from a [draft submission](mail-v1-drafts.md#submit-a-reviewed-draft)
or direct send. A draft send can report `recall_status: available` to
indicate eligibility. Request recall only after delivery, within 24 hours
of sending. Mail can still refuse, for example during domain migration.
For a pending scheduled send, use `cancel_scheduled_send` instead.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::mail::MailRecallOutcome;

# async fn recall_delivered(client: &LarkClient, message_id: &str, user: &RequestOption) -> Result<(), LarkError> {
let sent = client.mail().user_mailbox_sent_message;
let response = sent.recall("me", message_id, user).await?;
match response.outcome() {
    MailRecallOutcome::Unavailable(reason) => {
        // Show the restriction only to the mailbox owner.
#       let _ = reason;
        return Ok(());
    }
    MailRecallOutcome::Accepted => {}
    _ => {
        // Unknown status. Check progress separately before taking action.
        return Ok(());
    }
}

let snapshot = sent.get_recall_detail("me", message_id, user).await?;
if let Some(data) = snapshot.data {
    if data.recall_status.as_deref() == Some("done") {
        let result = data.recall_result;
        for recipient in data.items.into_iter().flatten() {
            // Inspect each failure and any mailing list counts privately.
#           let _ = (recipient.status, recipient.fail_reason, recipient.mailing_list_failure_count);
        }
#       let _ = result;
    }
}
# Ok(())
# }
```

Only `available` on the recall response indicates acceptance. An HTTP 200
with `code: 0` can still contain `unavailable`. The typed submission's
`success()` reports acceptance only. A `done` snapshot can include failures.
While `in_progress`, query again later if needed. The SDK never polls.

A recall POST makes one attempt and follows no redirects. If it times out,
query progress with the same message ID before deciding what to do next.
The GET uses normal retries. Keep addresses, reasons and raw responses private.

## List IDs and fetch previews

Use a folder ID or a label ID for a list page of 1–20 IDs. Pass the returned
page token unchanged when `has_more` is true. Omitting `only_unread` leaves
the parameter out of the request. An explicit false is sent as `false`.

Each `batch_get` sends one batch. Choose batches explicitly and match returned
messages by ID because an ID can be missing or arrive out of order.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::mail::{
    BatchGetUserMailboxMessageReqBody, ListUserMailboxMessageQuery, MailMessageFormat,
};

# async fn previews(client: &LarkClient, user: &RequestOption) -> Result<(), LarkError> {
let messages = client.mail().user_mailbox_message;
let query = ListUserMailboxMessageQuery::new("me")
    .label_id("FLAGGED")
    .page(PageQuery::new().page_size(10));
if let Some(page) = messages.list_by_query(&query, user).await?.data {
    let ids: Vec<_> = page.items.iter().map(String::as_str).collect();
    if !ids.is_empty() {
        let body = BatchGetUserMailboxMessageReqBody::new(&ids)
            .format(MailMessageFormat::Metadata);
        if let Some(batch) = messages.batch_get("me", &body, user).await?.data {
            for id in ids {
                let found = batch.messages.iter().find(|m| m.message_id.as_deref() == Some(id));
                if let Some(message) = found {
                    let preview = message.decode_body_preview()?;
                    // Display the preview only to an authorized reader.
#                   let _ = preview;
                } else {
                    // Record the missing result for this ID.
                }
            }
        }
    }
}
# Ok(())
# }
```

## Read a message from an event

Pass the mailbox and message ID from a [mail delivery event](events-and-channels.md)
to the read operation. `Metadata` requests a preview, `PlainTextFull` requests
plain text without HTML and `Full` requests both. The positional `get` and
`list` methods remain available and omit the new parameters.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::mail::{GetUserMailboxMessageQuery, MailMessageFormat};

# async fn read(client: &LarkClient, user: &RequestOption, mailbox: &str, id: &str) -> Result<(), LarkError> {
let query = GetUserMailboxMessageQuery::new(mailbox, id)
    .format(MailMessageFormat::PlainTextFull);
let response = client.mail().user_mailbox_message.get_by_query(&query, user).await?;
if let Some(message) = response.data.and_then(|data| data.message) {
    let text = message.decode_body_plain_text()?;
#   let _ = text;
}
# Ok(())
# }
```

`Message` retains the original Base64URL fields. The preview, plain text and
`decode_body_html()` helpers accept padded or unpadded input. An absent field
returns `None`, an empty field returns an empty string, and malformed Base64URL
or UTF-8 yields `LarkError::MailBodyDecode`. Decoding never substitutes the
preview for missing text. Treat decoded HTML and search snippets as untrusted.

## Search and resume

Use `user_mailbox.search` for one page or `search_pages` for lazy traversal.
Combine a keyword of up to 50 characters with sender, recipient, subject,
folder, label, attachment, unread or receipt-time filters. Filter-only
requests omit the keyword. Search uses folder and label **names**, including
nested names such as `Team/Updates`. Supply both receipt-time bounds as
RFC 3339 timestamps with offsets and keep the range within one year.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::mail::{
    BatchGetUserMailboxMessageReqBody, MailMessageFormat, SearchUserMailboxQuery,
};

# async fn search(client: &LarkClient, user: &RequestOption, resume: Option<&str>) -> Result<(), LarkError> {
let mail = client.mail();
let query = SearchUserMailboxQuery::new("me")
    .subject("invoice")
    .has_attachment(true)
    .page(PageQuery::new().page_size(15).page_token(resume));
let mut pages = mail.user_mailbox.search_pages(query, user);
while let Some(response) = pages.next().await? {
    let Some(page) = response.data else { continue };
    if page.notice.is_some() {
        // Check for incomplete results or a truncated query.
    }
    let ids: Vec<_> = page.items.iter().flatten()
        .filter_map(|hit| hit.meta_data.as_ref()?.message_biz_id.as_deref())
        .collect();
    if !ids.is_empty() {
        let body = BatchGetUserMailboxMessageReqBody::new(&ids)
            .format(MailMessageFormat::Metadata);
        let batch = mail.user_mailbox_message.batch_get("me", &body, user).await?;
#       let _ = batch;
    }
}
# Ok(())
# }
```

The service defaults to 15 hits per page and accepts 1–15. An empty page
can still have a continuation. Check each page's `total` and `notice`.
Use `meta_data.message_biz_id` for the explicit follow-up read. The hit's
`id` is kept separately. A failed request leaves `pages.next_page_token()`
unchanged for retry. Missing or repeated continuations terminate traversal
with a pagination error. Keep successful response data and raw bytes private.

## Download message and template attachments

First ask for signed links. These GETs use the configured platform retry
policy. Pass the original IDs, including any literal percent signs. Each
attachment ID becomes a separate `attachment_ids` query parameter. Use a
user token for `me`, or supply the mailbox address for user or tenant access.
Tenant access also requires permission to read the mailbox data.

| Resource | Required scope | Partial failures |
| --- | --- | --- |
| [Message attachment](https://open.feishu.cn/api-explorer?from=op_doc_tab&apiName=download_url&project=mail&resource=user_mailbox.message.attachment&version=v1) | `mail:user_mailbox.message.body:read` | `failed_ids` and `failed_reasons` |
| [Template attachment](https://open.feishu.cn/api-explorer?from=op_doc_tab&apiName=download_url&project=mail&resource=user_mailbox.template.attachment&version=v1) | `mail:user_mailbox.message:readonly` | `failed_reasons` |

A successful lookup can still omit a link. Match by `attachment_id` and
check the failures. The [Go SDK](https://github.com/larksuite/oapi-sdk-go/blob/e3861dc9/service/mail/v1/resource.go#L2477-L2485)
documents a two-hour lifetime and two uses per message link. Template links
may have different limits. Keep signed URLs and raw response data private.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn download(client: &LarkClient, user: &RequestOption, message_id: &str, attachment_id: &str) -> Result<Option<Vec<u8>>, LarkError> {
let attachments = client.mail().user_mailbox_message_attachment;
let response = attachments
    .download_url("me", message_id, &[attachment_id], user)
    .await?;
let Some(data) = response.data else { return Ok(None) };
let link = data.download_urls.iter()
    .find(|item| item.attachment_id.as_deref() == Some(attachment_id))
    .and_then(|item| item.download_url.as_deref());
let Some(url) = link else {
    // Inspect data.failed_ids and data.failed_reasons for this attachment.
    return Ok(None);
};
let max_bytes = 8 * 1024 * 1024; // Application limit of 8 MiB.
Ok(Some(attachments.download(url, max_bytes).await?))
# }
```

For a personal template, use `client.mail().user_mailbox_template_attachment`
and pass the template ID in place of the message ID. Both resources leave
the download decision to the caller.

Pass only trusted HTTPS links returned by the service to `download`. It
performs one external GET, bypasses the platform URL resolver and omits
platform tokens, DPoP proofs and default headers. It follows no redirects
and makes no retries. The client timeout applies to the request and to
gaps between body chunks. Only a complete HTTP 200 body is returned. The
inclusive byte limit applies even without a declared length. Zero permits
only an empty file. See [attachment errors](api-errors.md#mail-attachment-downloads).
