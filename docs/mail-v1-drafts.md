# Manage, send and schedule Mail drafts

Use `client.mail().user_mailbox_draft` with a user token. Pass `me` for the
user's primary mailbox or supply the original mailbox address. Leave path
IDs and page tokens unescaped. Use these permissions for the selected operation.

| Operation | Scope |
| --- | --- |
| List and read | `mail:user_mailbox.message:readonly` |
| Create, replace and delete | `mail:user_mailbox.message:modify` |
| Send, schedule and cancel | `mail:user_mailbox.message:send` |

## Save and review

Pass the complete EML as bytes, including headers and any MIME attachments.
The SDK checks the size before Base64URL encoding and accepts up to 37.5 MiB.
It leaves EML composition to the caller.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::mail::MailDraftFormat;

# async fn review(client: &LarkClient, user: &RequestOption, eml: &[u8]) -> Result<(), LarkError> {
let drafts = client.mail().user_mailbox_draft;
let saved = drafts.create("me", eml, user).await?;
if let Some(data) = saved.data {
    let preview_link = data.reference;
    if let Some(id) = data.draft.and_then(|draft| draft.id) {
        let response = drafts.get("me", &id, Some(MailDraftFormat::Raw), user).await?;
        let message = response.data.and_then(|data| data.draft).and_then(|d| d.message);
        let encoded_eml = message.and_then(|m| m.raw);
        // Decode the Base64URL value before editing the EML bytes.
#       let _ = (preview_link, encoded_eml);
    }
}
# Ok(())
# }
```

Use `None` for the service default or request `Metadata`, `Full` or `Raw`.
Keep preview links, raw responses and draft contents private.
`update("me", draft_id, eml, user)` **replaces the entire message**, including
recipients and attachments. Use the latest returned draft ID and preview link.
`delete("me", draft_id, user)` permanently removes the draft.

## List draft IDs

`list` returns one page of IDs. Request 1–100 items per page (default 20).
`list_pages` follows opaque continuations lazily and keeps the current
cursor after a failed request. A missing or repeated cursor with
`has_more: true` stops traversal with a pagination error.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;

# async fn list(client: &LarkClient, user: &RequestOption, resume: Option<&str>) -> Result<(), LarkError> {
let page = PageQuery::new().page_size(20).page_token(resume);
let mut pages = client.mail().user_mailbox_draft.list_pages("me", page, user);
while let Some(response) = pages.next().await? {
    if let Some(data) = response.data {
        for id in data.items.iter().filter_map(|draft| draft.id.as_deref()) {
            // Request details only for the drafts you need.
#           let _ = id;
        }
    }
    let resume_from = pages.next_page_token();
#   let _ = resume_from;
}
# Ok(())
# }
```

## Submit a reviewed draft

Choose `MailDraftSendTime::Now` for an immediate send with no body, or
`MailDraftSendTime::At(seconds)` for a Unix timestamp at least five minutes
ahead. Allow extra time for clock differences and transit. The SDK sends
the scheduled time as a decimal string.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::mail::{MailDraftSendOutcome, MailDraftSendTime};

# async fn schedule(client: &LarkClient, user: &RequestOption, draft_id: &str, seconds: i64) -> Result<Option<String>, LarkError> {
let drafts = client.mail().user_mailbox_draft;
let sent = drafts.send("me", draft_id, MailDraftSendTime::At(seconds), user).await?;
match sent.outcome() {
    MailDraftSendOutcome::Disabled(block) => {
        // Show the reason and guidance only to the authorized user. Stop here.
#       let _ = (&block.reason, &block.reference);
        Ok(None)
    }
    MailDraftSendOutcome::Accepted(message_id) => Ok(Some(message_id.to_owned())),
    _ => {
        // Check the mailbox before deciding whether to submit again.
        Ok(None)
    }
}
# }
```

A mailbox policy block overrides even a successful platform code and a
nonempty message ID. The typed send response reports `success()` only for
`Accepted`. The generic compatibility response retains its platform-code
semantics. Check `data.automation_send_disable` explicitly on that path.

To cancel a scheduled submission, call
`drafts.cancel_scheduled_send("me", message_id, user).await?` with the
**message ID**. Mail moves the message back to drafts. For delivery status,
[check each recipient](mail-v1-messages.md#send-once-and-check-delivery)
after the send time. For a delivered message, use the same message ID to
[request recall and check progress](mail-v1-messages.md#recall-a-delivered-message).
The SDK never polls or resubmits on your behalf.

Typed draft writes make one attempt. Raw and Go compatibility requests
also disable retries and redirects for the POST routes that create a draft,
send a draft, cancel a scheduled send or send a message directly. A timeout
can leave the outcome uncertain. Reads retain the configured retry policy.
