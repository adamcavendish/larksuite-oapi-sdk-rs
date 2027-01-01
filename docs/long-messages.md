# Long messages and text edits

Enable `messaging` to plan a multi-message delivery. It works without a
WebSocket connection. Use the [IM service](im-chat-and-feed-groups.md)
for a single send, reply or edit.

## Plan before sending

`LongMessage::text` produces text. `LongMessage::markdown` produces a
Markdown paragraph in a `zh_cn` post. `markdown_post` chooses a language
and title. The first part carries the title and mentions. Later parts use
the same language with an empty title. Each mention in a post is a
structured `at` element in a paragraph before the Markdown.

```rust
use larksuite_oapi_sdk_rs::messaging::LongMessage;
use larksuite_oapi_sdk_rs::service::im::{Destination, MentionTarget};
use larksuite_oapi_sdk_rs::id::PersonId;

let parent = "om_trigger".parse()?;
let author = PersonId::OpenId("ou_author".parse()?);
let plan = LongMessage::markdown_post("en_us", "Results", "First paragraph.\n\nSecond paragraph.")
    .mention(MentionTarget::Person(author))
    .uuid("report-42")
    .max_bytes(20)
    .max_request_bytes(1024)
    .prepare(Destination::reply_in_thread(&parent))?;
assert_eq!(plan.parts().len(), 2);
assert_eq!(plan.parts()[0].key(), "report-42");
assert_eq!(plan.parts()[1].key(), "report-42-2");
assert!(plan.parts().iter().all(|part| part.encoded_len() <= 1024));
# Ok::<(), larksuite_oapi_sdk_rs::LarkError>(())
```

Preparation performs no network requests. It checks every key and the
complete encoded body of each request. The optional `max_bytes` limit
counts the rendered fragment in UTF-8 bytes. `max_request_bytes` also
includes titles, mentions, the language wrapper, optional send mode, UUID,
recipient or reply flag and both levels of JSON escaping. It can only
lower the [IM limits](im-chat-and-feed-groups.md#content-and-editing).
The planner accepts at most 4 MiB of source, 1,024 parts and 16 MiB of
combined request bodies. Lower the part limit with `max_parts`. An empty
source or a limit too small for a complete unit fails during preparation.

The splitter prefers paragraphs, newlines and whitespace near the end of
a part. A long line can break between Unicode scalars. CRLF stays together.
In Markdown prose, pairs of backslashes stay together to preserve escapes.
Leading and trailing whitespace are retained. Backtick and tilde fences
can have up to three leading spaces. The closing run must use the same
character and be at least as long as the opening run. The splitter closes
a spanning fence and reopens it with the original language and indentation.
It also closes an unfinished final fence. `source_range()` identifies bytes
in the original input, before escaping. `inserted_prefix()` and
`inserted_suffix()` identify added delimiters. A split cannot introduce an
empty code block or turn literal markers into a fence. If these constraints
leave no usable boundary within the budget, preparation fails.

Raw text and Markdown allow platform tags. For external text, `escape_tags()`
replaces literal `<` with `&lt;` in ordinary prose. In Markdown it leaves
fenced code and paired, same-width backtick spans on one line intact.
Each such span must fit as a unit. A long link, list, table or other Markdown
construct may break across posts. The splitter does not validate links,
sanitize arbitrary Markdown, preserve grapheme clusters, or check that
a user is allowed to mention a particular recipient.

## Resume a stopped delivery

`prepare(destination)` keeps every part on its original route. To send one
new chat message and continue the rest as topic replies, use
`start_thread(&chat_id)` instead. Every reply targets the first confirmed
`MessageId`. The first receipt must confirm the chosen chat. Each reply
must confirm that chat and the first message as its root. An incomplete
receipt stops delivery. No reply falls back to the main chat.

```rust,no_run
use larksuite_oapi_sdk_rs::messaging::Delivery;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn deliver(plan: &mut Delivery, client: &LarkClient, option: &RequestOption)
    -> Result<(), LarkError>
{
    if let Err(error) = plan.send_all(client, option).await {
        eprintln!("Accepted {} parts, stopped at index {} ({:?})",
            plan.confirmed().len(), plan.next_index(), plan.stopped());
        return Err(error);
    }
    Ok(())
}
```

Use `send_next` to store each receipt before attempting the next part.
The first part uses your UUID or a generated UUID. Later keys append
`-2`, `-3` and so on. Keep the whole key family unique across deliveries.
The platform allows 50 characters per key and a one-hour deduplication
window. Persist the plan inputs, keys, boundaries and progress privately
if recovery must survive a process restart. Keep a pending record before
each write. Resume on the original `Delivery` to skip confirmed parts.
A fresh plan starts at part one even if given the same key. After a process
restart the application must reconcile its saved record and resume the
remaining requests explicitly. Never replay the whole plan to recover.

| Observation | Next step |
| --- | --- |
| `confirmed()` | Inspect each message ID and any original receipt. |
| `next_part()` | Inspect the stopped fragment and its key. `unattempted()` shows the remaining tail. |
| `NotSubmitted` or `Rejected` | Correct the cause and explicitly resume the same delivery if appropriate. |
| `Unconfirmed`, `InvalidReceipt` or a cancelled send | Reconcile the pending key, target and content with the platform before any further write. |
| Verified success | Call `confirm_sent(key, message_id)`. The ID is retained without inventing a response. |
| Verified absence | Call `confirm_not_sent(key)`, then resume with the original key and request. |

Each part uses the normal keyed [retry policy](im-chat-and-feed-groups.md#request-policy).
A failure returns a [structured error](api-errors.md). The SDK never
switches formats. After a definitive rejection the application can choose
a separate plain-text operation with a fresh key for the unsent content.
Do not send an alternative while the outcome is uncertain. Keep the
sending app, tenant and user fixed. The SDK checks the app ID, explicit
tenant key and use of a user token. It cannot verify who owns a rotated
token. An explicit `send_mode` requires user credentials.

## Edit one text message

```rust,no_run
use std::time::Duration;
use larksuite_oapi_sdk_rs::messaging::StreamUpdate;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn update(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
    let mut edit = StreamUpdate::new("om_existing".parse()?, Duration::from_secs(2));
    edit.push("Processing")?;
    edit.flush(client, option).await?;
    edit.push(" complete")?;
    edit.finish(client, option).await?;
    Ok(())
}
```

The first nonempty flush is immediate. Later pushes accumulate until
the next due flush. Only a successful PUT advances the throttle. A failed
flush preserves pending text. Check the submission state before retrying.
A cancelled PUT can still take effect. Check the message on the platform
before explicitly submitting the next snapshot.
`finish` bypasses the throttle, skips an unchanged buffer and prevents
later pushes after success. Edits never split into new messages.

`push` checks each fragment against the remaining encoded PUT budget.
An oversized fragment leaves the last valid buffer available for a final
flush. After an edit succeeds or may have been submitted, later edits must
use the same application, explicit tenant and token kind. Verify the owner
of any replacement credential in the application.

## Migrate from 0.4

| Earlier API | Current API |
| --- | --- |
| `channel::split_text`, `channel::split_markdown` with character counts | Plan with `LongMessage` and inspect `parts()` with byte limits. |
| `send_markdown_chunks`, which submitted text | Use `LongMessage::markdown` for actual posts, or `LongMessage::text` to retain text delivery. |
| Automatic splitting or format fallback | Select a single IM request or an explicit delivery. Keep any confirmed progress. |
| `channel::StreamUpdate` and `flush_stream_text` | `messaging::StreamUpdate` with fallible `push`, `flush` and `finish`. |
