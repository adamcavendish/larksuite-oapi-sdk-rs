# IM chats and feed groups

Use `client.im()` for IM v1 resources and `client.im_v2().chat()` for group
search. The nickname, notification and feed group methods operate on the
user identified by
`RequestOption::user_access_token`. Parse unescaped values as [typed identifiers](identifiers.md) and let the SDK
encode path segments. These JSON methods reject custom `Authorization` headers
and file download mode.

## Sending and forwarding messages

Each `SendMessage` combines one `Destination` and one `OutboundContent`.
Choose a `Recipient` for a new message. For a reply, choose the parent by
its `MessageId`. The destination fixes both the route and the reply mode.

| Destination | Request |
| --- | --- |
| `Create(recipient)` | Create with the matching `receive_id_type` and address |
| `reply(&parent)` | Reply with the platform default |
| `reply_normally(&parent)` | Reply with `reply_in_thread: false` |
| `reply_in_thread(&parent)` | Reply with `reply_in_thread: true` |

```rust,no_run
use larksuite_oapi_sdk_rs::id::{ChatId, MessageId};
use larksuite_oapi_sdk_rs::service::im::{Destination, MessageReceipt, OutboundContent, SendMessage};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn answer(
    client: &LarkClient, chat: &ChatId, parent: &MessageId,
    answer: &str, key: &str, option: &RequestOption,
) -> Result<MessageReceipt, LarkError> {
    let request = SendMessage::new(
        Destination::reply_in_thread(parent),
        OutboundContent::markdown(answer),
    ).expect_chat(chat).uuid(key);
    client.im().message.send(&request, option).await
}
```

`MessageReceipt::message_id()` is the new, confirmed ID. Use `parent_id()`,
`root_id()`, `thread_id()`, `upper_message_id()` and `sync_to_chat_info()`
for the relationships the platform returned. A reply target may itself be
a reply. In a topic the [reported parent](https://open.feishu.cn/document/server-docs/im-v1/message/reply)
can be the topic root. The SDK never infers a root or thread from the target. The sender
rejects a different returned chat for an explicit chat destination.
`expect_chat` and `expect_root` additionally require those fields to be
present. Missing fields, invalid IDs and conflicting values retain distinct
errors and HTTP diagnostics. `data()` and `api_resp()` expose the full private
response. Keep both out of logs.

Successful submission does not prove that a person has seen the message.
Check [submission state](api-errors.md) on failure. If a write is unconfirmed
or its receipt is invalid, reconcile the outcome before deciding to send
again. To split a long reply, use the optional [long message workflow](long-messages.md).
The SDK never retries a success with missing data, switches formats
or reroutes a failed reply. Platform code `230049` means that the platform
is still sending the message. Treat it as an unconfirmed submission.

### Content and editing

Use `OutboundContent::text` for text and `markdown` for a Markdown post.
`text_with_mentions` escapes labels and IDs. Choose `MentionTarget::Person`
with an explicit user namespace or `MentionTarget::Everyone` for the entire
chat. Text can still contain platform markup. Use `RichPost` and `PostBody`
for translations and structured `PostElement` paragraphs. Markdown, images
and videos each need their own paragraph. Use `attachment` to reference an
existing image, file, recording, video with optional cover or sticker key.
Bots can send files they uploaded and stickers they received. Sending
another owner's file can fail with `230017`. Download and re-upload it
explicitly if your application has permission. `share_user` takes an Open ID and `share_chat` takes
a Chat ID. Use `card` for a checked [card, template or entity](cards.md).

`SendMessage::encoded_len` counts UTF-8 bytes including the outer JSON,
escaped content, address, mode and UUID. The sender limits text to 150 KiB
and posts and cards to 30 KiB per request. Platform styling or template
expansion can still exceed the server limit. See the
[message content reference](https://open.feishu.cn/document/server-docs/im-v1/message-content-description/create_json).

Use `message.update` with `EditableContent::Text` or `EditableContent::Post`,
`message.patch` with a shared card, and `message.delete` to recall a message.
An empty success is valid for these three operations. A reaction has its own
receipt. Use `ReactionType::new("THUMBSUP")?` with `message_reaction.create`,
then pass `receipt.message_id()` and `receipt.reaction_id()` to
`message_reaction.delete`. For reaction batches retain per-message cursors
and inspect omissions in each page.

### Identity and forwarding

Use `client.im()` with a user or tenant token to let the platform choose
the sending mode. To select a mode explicitly, use a user access token and
call `with_send_mode` on the IM handle. `MessageSendMode::Delegated` sends
on behalf of the user. `MessageSendMode::Proactive` requests a proactive
send. The SDK adds `send_mode` to the JSON body of `message.send` (create and
reply), `message.forward`, `message.merge_forward` and
`thread.forward` on that handle. A fresh handle omits the field.

```rust,no_run
use larksuite_oapi_sdk_rs::service::im::{ForwardTarget, MessageSendMode, Recipient};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn forward(client: &LarkClient, token: String, uuid: &str) -> Result<(), LarkError> {
    let option = RequestOption {
        user_access_token: Some(token),
        ..Default::default()
    };
    let im = client.im().with_send_mode(MessageSendMode::Delegated);
    let recipient = Recipient::Chat("oc_target".parse()?);
    im.message.forward(&"om_source".parse()?, ForwardTarget::Recipient(&recipient), Some(uuid), &option).await?;
    Ok(())
}
```

Use `message.forward` for one message and `thread.forward` for one topic.
Both return the new message receipt. `message.merge_forward` accepts 1–100
message IDs from one chat. Inspect `data.message` and
`data.invalid_message_id_list` separately. A successful response can list
items the platform could not forward. Each forwarding operation accepts
`ForwardTarget::Recipient(&recipient)` or `ForwardTarget::Thread(&thread_id)`.
The latter sets `receive_id_type=thread_id`. A conflicting chat or topic
in the returned message makes the receipt invalid.

Generate a unique key per logical delivery. Reuse it only with the same
destination and content within Lark's one-hour deduplication window.
The typed methods accept up to 50 characters and reject blank keys and
control characters before token lookup. Omit the key to submit once.
See [send](https://open.feishu.cn/document/server-docs/im-v1/message/create),
[reply](https://open.feishu.cn/document/server-docs/im-v1/message/reply),
[forward](https://open.feishu.cn/document/server-docs/im-v1/message/forward),
[merge forward](https://open.feishu.cn/document/server-docs/im-v1/message/merge_forward)
and [forward a topic](https://open.feishu.cn/document/im-v1/message/forward-2).

Pass unescaped message and thread IDs to reply and forward methods. The
SDK encodes each ID as a single path segment.

### Upgrading from 0.4

| Old API | Replacement |
| --- | --- |
| `CreateMessageReqBody` and `ReplyMessageReqBody` | `SendMessage::new(destination, content)` and `message.send` |
| Optional `msg_type` and `content` strings | A matching `OutboundContent` constructor. Use raw requests for unsupported wire types. |
| `UpdateMessageReqBody` and `PatchMessageReqBody` | `EditableContent` for PUT, a `PatchableCard` for PATCH |
| Forwarding body wrappers | Pass the source, `ForwardTarget`, optional UUID and request options directly |
| `SendInput`, `SendTarget` and `SendResult` | `SendMessage`, `Destination` and `MessageReceipt` via `client.im().message.send` |
| `ChannelMessaging` and forwarding methods on `Channel` | Use IM directly for one send, edit, upload or download. Use [messaging](long-messages.md) for ordered sends and throttled edits. |
| Implicit format fallback, rerouting and splitting | Select one request at a time. Preserve confirmed receipts before starting a new submission. |

### Request policy

The following rules cover the typed and raw APIs. IM paths start with
`/open-apis/im/v1/`. The Go compatibility bridge also exposes message
search and reaction batch queries. It has no other entries in this table.
All listed routes omit identifiers, queries, bodies and server echoes from
SDK diagnostics. The raw API still returns the original response bytes.

| Method and path | Token | Replay |
| --- | --- | --- |
| POST `messages`, `messages/:id/reply` | User or tenant | Only with a JSON body `uuid` |
| POST `messages/:id/forward`, `messages/merge_forward`, `threads/:id/forward` | User or tenant | Only with a single query `uuid` |
| POST `files`, `images` | User or tenant | Once |
| PUT, PATCH, DELETE `messages/:id` | User or tenant | Once |
| POST `messages/:id/reactions`, DELETE `messages/:id/reactions/:reaction_id` | User or tenant | Once |
| POST `messages/:id/push_follow_up`, PATCH `messages/:id/urgent_app`, `urgent_phone`, `urgent_sms` | Tenant | Once |
| GET `messages`, `messages/mget`, `messages/:id`, `messages/:id/read_users`, `messages/:id/reactions` | User or tenant | Read |
| POST `messages/search`, `messages/reactions/batch_query` | User or tenant | Read |
| POST `messages/read_status` | User | Read |
| GET `files/:key`, `images/:key`, `messages/:id/resources/:key` | User or tenant | Read with separate download recovery |
| CardKit v1 POST `cards`, `card_instances` and element or batch creation, PUT, PATCH or DELETE of cards, instances, settings and elements | Tenant | Once, even with a mutation UUID |
| GET `/open-apis/docx/v1/documents/:id/raw_content` | User or tenant | Read |
| GET `/open-apis/application/v6/scopes` | Tenant | Read |

Reads keep the usual attempt and redirect policy. Writes never follow
redirects. A keyed delivery may retry within `max_attempts` at the same
resolved URL. A gateway must preserve the forwarding key. A rejected
managed token can be replaced once if another attempt is available. A
caller-supplied token stays selected. With managed tokens disabled, pass
an explicit token. Use `RequestOption` for credentials and keep download
mode off for JSON operations.

For raw requests, declare the supported token type and use `ReqBody::Json`.
Put forwarding keys in `query_params`. A blank key, duplicate query keys,
an embedded query string or an unrecognized payload cannot enable a retry.
Check the destination before resubmitting after an ambiguous timeout.

## Reading received messages

Use `message.decode()?` for an IM get, list, mget or forwarded child. The
[event API](events-and-channels.md#im-message-receive-events) uses the same
decoder. It checks the message ID and its relationships, then parses that
item's embedded JSON locally. Use `decode_content(&options)` for a preview
that does not need the identifiers.

```rust
use larksuite_oapi_sdk_rs::service::im::{ContentKind, DecodeOptions, Message, RenderStyle};
use larksuite_oapi_sdk_rs::LarkError;

fn preview(message: &Message) -> Result<Option<String>, LarkError> {
    let options = DecodeOptions::default().locale("en_us").max_text_bytes(4096);
    let decoded = message.decode_with(&options)?;
    let content = decoded.content();
    if matches!(content.kind(), ContentKind::Unknown | ContentKind::Deleted) {
        return Ok(None);
    }
    // A non-text message can still carry downloadable attachments.
    for attachment in content.attachments() {
        let _request = attachment.download(decoded.message_id());
    }
    let rendered = content.render(RenderStyle::WithPlaceholders, 4096);
    Ok(Some(rendered.into_string()))
}
```

`text()` is a plain UTF-8 preview. Check `is_truncated()` separately, since
an empty string can be valid. For example, an image has an attachment and
no plain text. `parts()` preserves visible elements and unknown tags in
order. `mentions()` lists references, including repetitions. Use the original
mention records to verify identities. The SDK never fetches people, linked
messages or resources while decoding. Treat all content, including
`RenderStyle::Markdown`, as untrusted input.

Rich text uses a direct body or one locale, preferring the requested locale
then `zh_cn`, `en_us`, `ja_jp` and finally the first locale in lexical
order. A nonempty `content_v2` wins over `content`. Code fences suppress
inline mention and image expansion. A card may be simplified, a direct
document, or wrapped in `json_card`. The reader extracts visible labels
and referenced resources without rendering callback values or guessing at
unknown components. See the [receive inventory](card-protocol.md#received-message-cards).
Receiving a card does not validate it for sending.

The default input budget is 1 MiB including mention keys, names and
reparsed JSON strings. Decoding also limits retained part data to 1 MiB,
nodes to 32,768, container depth to 48 (hard maximum 64) and nested JSON
strings to 16. Exceeding a decode limit returns `MessageContentError::Limit`.
The independent 64 KiB preview limit counts separators and the ellipsis,
and leaves structured parts intact.

### Migrating received fields

REST `msg_type.as_str()` and event `content.as_str()` now borrow an optional
string from `MessageField`. Use `invalid_value()` to inspect a wrong type.
Replace direct REST `body.content` field access with `body.content()`. The
original body is available through `body.raw()`, and `DecodedContent::raw()`
borrows the original embedded string. It can contain private metadata.

A future type keeps its name and raw content as `ContentKind::Unknown`.
A deleted message skips parsing. Missing fields, incompatible types and
malformed known content are separate `error.message_content_error()`
cases. Decode each page item individually to keep other results available.

## Reading a reference

A trigger's `message_id`, `parent_id` and `root_id` can all differ. A
`thread_id` identifies a topic. Choose the message to read and check that
your application permits the lookup. For example, two people can refer to
the same alert while continuing in separate threads.

```rust,no_run
use larksuite_oapi_sdk_rs::events::im::P2MessageReceiveV1;
use larksuite_oapi_sdk_rs::service::im::{
    DecodeOptions, ForwardBody, ForwardOptions, MessageCardFormat, MessageReference,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn read_root(
    client: &LarkClient,
    trigger: &P2MessageReceiveV1,
    option: &RequestOption,
) -> Result<(), LarkError> {
    let ids = trigger.message.identifiers()?;
    let (Some(root), Some(chat)) = (ids.root_id(), ids.chat_id()) else {
        return Ok(());
    };
    let target = MessageReference::new(root).in_chat(chat);
    let query = target.query()
        .with_sender_name(true)
        .card_format(MessageCardFormat::Original);
    let response = client.im().message.get_by_query(&query, option).await?;
    let selected = response.resolve(target)?;

    if selected.msg_type.as_str() == Some("merge_forward") {
        let limits = ForwardOptions::default().max_depth(4).max_text_bytes(8192);
        let tree = response.expand_forward(target, &limits)?;
        for entry in &tree.entries {
            if let ForwardBody::Text(preview) = &entry.body {
                let _untrusted = preview.as_str();
            }
        }
        let _partial = tree.omitted_items > 0
            || tree.depth_limited
            || tree.text_limited
            || tree.entries.iter().any(|entry| {
                matches!(&entry.body, ForwardBody::Unknown | ForwardBody::Unreadable(_))
            });
    } else {
        let _content = selected.decode_content(&DecodeOptions::default())?;
    }
    Ok(())
}
```

`resolve` requires a unique, live, top-level message with the requested
ID. Use `.in_chat(chat)` and `.in_thread(thread)` to require evidence on
that message itself. An alert shared by multiple threads might have no
thread of its own. Missing, invalid and conflicting evidence is reported
through [response errors](api-errors.md). The original response retains
all items, including unrelated ones. Only use the verified result for a
scoped read.

`expand_forward` repeats these checks and follows explicit
`upper_message_id` links locally. It visits siblings in response order.
A deleted item has a marker and no visible subtree. Ambiguous IDs, invalid
links, unrelated roots and disconnected cycles contribute to
`omitted_items`. Source chat and thread IDs are historical context. Check
access to the selected root separately from any access to the source.
Inspect `ForwardBody::Unknown` and `ForwardBody::Unreadable` separately
from truncation. None of these operations performs another request.

By default expansion rejects more than 1,024 input items with
`MessageContentError::Limit(ContentLimit::ForwardItems)` before selecting
a root. It visits eight levels below it and shares 64 KiB of UTF-8 preview
text across the descendants. Use `decode_options` for a preferred locale
or smaller per-item limits. Input limits apply to the items already
received. They do not limit HTTP response size.

### Choosing the card format

The [get](https://open.feishu.cn/document/server-docs/im-v1/message/get)
and [list](https://open.feishu.cn/document/server-docs/im-v1/message/list)
endpoints document the receive shape and original card document. The
[official CLI](https://github.com/larksuite/cli/blob/7beffb086d7fa3c5b843d8affa7c089f49cfc65e/shortcuts/im/convert_lib/merge.go#L209)
also requests a raw representation. The actual shape may vary by tenant
and card version.

| Representation | Get and list | Batch lookup |
| --- | --- | --- |
| Receive format | Omit `card_format` | Omit `raw_card_content` |
| Original document (`user_card_content`) | `.card_format(MessageCardFormat::Original)` | Unconfirmed |
| Raw content (`raw_card_content`) | `.card_format(MessageCardFormat::Raw)` | `.raw_card_content(true)` |

The three queries omit sender names by default. An explicit
`.with_sender_name(false)` sends `false`. A sender can include
`sender_name`, `sender_i18n_names` and `open_bot_id`. A bot's open ID can
differ from its app ID.

## Reading chat and thread history

Use a user or tenant token with message read access. Depending on the chat
and identity, additional group or direct-message permissions can apply.
For one page with the service defaults call
`message.list(MessageContainer::Chat(chat), option)` or
`message.list(MessageContainer::Thread(thread), option)`. Replace positional
filters with a `ListMessageQuery` passed to `list_by_query`, `list_pages`
or `list_by_iterator`. Each query binds the container kind to its ID.
When migrating from `list_by_iterator(...).page_token(token)`, set the
cursor on the query with
`message.list_by_iterator(query.page_token(token), option)`.

A normal group returns only the topic root in chat history. Supply
`ListMessageQuery::thread(thread)` to read replies. The time filters and
the [topic group root filter](https://github.com/larksuite/oapi-sdk-go/blob/v3.12.0/service/im/v1/model.go#L14168)
require a chat. The service defaults to ascending creation time and 20
items per page. Page sizes range from 1 to 50.

Both `list_pages(query, option)` and `list_by_iterator(query, option)`
borrow the request options for the whole traversal. Call `next().await?`
to advance. Start a fresh traversal to change an explicit access token.
Keep a cursor with the query and identity that supplied it. Each new
iterator has its own buffer, item limit and cursor history.

`list_pages` makes one logical read per step and returns empty pages too.
Missing or repeated continuation tokens when `has_more` is true end the
traversal with an error. A failed read keeps the cursor for retry. The item
iterator stops at the first empty page and can buffer messages beyond an
item limit. Its last nonempty page token may skip buffered items if used
to resume.

### Finding messages near an anchor

This application reads at most four pages within five seconds on either
side of the anchor. A request covers whole Unix seconds. Check each
millisecond timestamp against the original inclusive window and keep
reading across a split second. Return a partial result if a timestamp or
identity is missing, the server omits completion evidence, or the budget
ends with more pages available.

```rust,no_run
use std::collections::HashSet;
use larksuite_oapi_sdk_rs::id::{ChatId, MessageId};
use larksuite_oapi_sdk_rs::service::im::{HistoryWindow, ListMessageQuery, MessageOrder};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn nearby(
    client: &LarkClient,
    chat: &ChatId,
    anchor_ms: i64,
    option: &RequestOption,
) -> Result<(Vec<MessageId>, bool), LarkError> {
    let window = HistoryWindow::around(anchor_ms, 5000, 5000)?;
    let query = ListMessageQuery::chat(chat)
        .window(window)
        .order(MessageOrder::Ascending)
        .page_size(50);
    let mut pages = client.im().message.list_pages(query, option);
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    let mut partial = false;
    for _ in 0..4 {
        let Some(page) = pages.next().await? else { break };
        let data = page.into_data()?;
        partial |= data.has_more.is_none() || data.items.is_none();
        for item in data.items.into_iter().flatten() {
            let (Some(id), Ok(Some(time))) = (item.message_id.valid(), item.create_time_ms()) else {
                partial = true;
                continue;
            };
            if item.chat_id.valid() != Some(chat)
                || !matches!(item.upper_message_id.optional(), Ok(None))
            {
                partial = true;
                continue;
            }
            if item.deleted != Some(true) && window.contains(time) && seen.insert(id.clone()) {
                ids.push(id.clone());
            }
        }
    }
    partial |= pages.next_page_token().is_some();
    Ok((ids, partial))
}
```

Message and chat searches still use their own filters and ISO 8601 time
fields. Use the typed IDs from search metadata in a separate history or
message query. Search never triggers this read automatically.

## Uploading files and images

Call `client.im().upload` with one `UploadSource` and a user or tenant token.
Both [message images](https://open.feishu.cn/document/server-docs/im-v1/image/create)
and [files](https://open.feishu.cn/document/server-docs/im-v1/file/create)
require `im:resource` or `im:resource:upload`. The SDK accepts nonempty images
up to 10 MiB and files up to 30 MiB. Lower the limit with `max_bytes`.

```rust,no_run
use larksuite_oapi_sdk_rs::service::im::{Attachment, MediaUpload, UploadFileType, UploadSource};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn upload_report(client: &LarkClient, option: &RequestOption, pdf: Vec<u8>)
    -> Result<Attachment, LarkError>
{
    let upload = MediaUpload::file(UploadSource::Bytes(pdf), "report.pdf", UploadFileType::Pdf)
        .max_bytes(2 * 1024 * 1024);
    client.im().upload(upload, option).await
}
```

Save the returned `Attachment` before submitting a message. The upload needs
no recipient. Sending a message with the resulting key performs no file read
or upload. If delivery fails, reconcile it using the original delivery key.
An upload timeout or an incomplete receipt may mean the platform already
stored the file. Uploads have no idempotency key. Each call, including the
lower-level `file.create` and `image.create` methods, sends at most one upload
POST even after a timeout, redirect or token rejection.

For bot delivery, use file and image keys uploaded by the sending bot.
A key from an incoming message identifies an attachment for download and
does not prove ownership. The [send API](https://open.feishu.cn/document/server-docs/im-v1/message/create)
can reject a resource owned by someone else with code `230017`. If your
application is authorized to copy it, explicitly download and upload it
under the sending identity. A [sticker](https://open.feishu.cn/document/server-docs/im-v1/message/create_json)
uses the key the bot received for that sticker.

| Constructor | File type sent | Other inputs |
| --- | --- | --- |
| `MediaUpload::image` | Message image | None |
| `MediaUpload::file` | `stream`, `pdf`, `doc`, `xls` or `ppt` | Display name with extension and `UploadFileType` |
| `MediaUpload::audio` | `opus` | Display name with extension and `MediaDuration` |
| `MediaUpload::video` | `mp4` | Display name with extension and `MediaDuration` |

Use `MediaDuration::Omit` or `MediaDuration::Milliseconds` with a positive
value. The `messaging` feature adds `Infer` for a single Ogg Opus stream or
an MP4 movie header. Missing or invalid timing data stops the upload.
These checks do not validate the media contents.

Owned bytes work with default features. Enable `messaging` for
[`Path` and `File` sources](../examples/im_upload_download.rs) or a public
HTTP(S) `Url`. The application authorizes the source, including symlinks.
The SDK reads regular files from the start on a blocking worker. It checks
both the handle's size and the bytes read. A URL fetch uses a separate
15-second deadline, pins a resolved public address, sends no Lark credentials
and rejects redirects. The SDK buffers the selected source before submission.

When migrating from `UploadInput`, choose a single source explicitly. For
low-level multipart requests, `FormDataBuilder::file` still takes a
`Vec<u8>`. Direct literals now use `FormDataValue::File { data: bytes.into(),
.. }` to share the allocation when the request is cloned.

## Downloading message attachments

Use `get_complete_stream_by_query` with a user or tenant token and message
read access (`im:message:readonly`). Pass a `MessageId` and the matching `FileKey` or
`ImageKey` to the `file` or `image` constructor. The stream reports the whole attachment size
when known. Before reading any bytes, you can inspect `file_name()` and
`content_type()`. Both come from the first accepted response and are
untrusted. Later ranges cannot replace them. The content type includes
parameters such as `charset`. Missing, empty, repeated or non-text
Content-Type headers yield `None`.

A received `Attachment` can construct the query from its source message ID.
Images select the image route. Files, audio and video select the file route.
A sticker has no documented download type and returns `None`.
For small attachments, call `collect_limited` **before** reading any chunks.
The limit applies to the declared length and to the bytes actually received.
The result includes the bytes and initial metadata only after successful EOF.

```rust,no_run
use larksuite_oapi_sdk_rs::id::MessageId;
use larksuite_oapi_sdk_rs::service::im::{Attachment, DownloadedAttachment};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn read_small(client: &LarkClient, option: &RequestOption,
    source: &MessageId, attachment: &Attachment)
    -> Result<Option<DownloadedAttachment>, LarkError>
{
    let Some(query) = attachment.download(source) else { return Ok(None) };
    let stream = client.im().message_resource
        .get_complete_stream_by_query(&query, option).await?;
    stream.collect_limited(1024 * 1024).await.map(Some)
}
```

A PDF importer can check the declared type before staging the
file. It should still validate the contents before publishing the file.
Here the download can resume once even on a client with `max_attempts(1)`.

```rust,no_run
use tokio::io::AsyncWriteExt;
use larksuite_oapi_sdk_rs::service::im::{CompleteDownloadOptions, GetMessageResourceDownloadQuery};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

# async fn save(client: &LarkClient, option: &RequestOption, mut staging: tokio::fs::File) -> Result<(), Box<dyn std::error::Error>> {
let message = "om_message".parse()?;
let file = "file_key".parse()?;
let query = GetMessageResourceDownloadQuery::file(&message, &file);
let options = CompleteDownloadOptions::default().max_resume_attempts(1);
let mut stream = client.im().message_resource
    .get_complete_stream_with_options(&query, option, &options).await?;
let content_type = stream.content_type().ok_or("missing attachment type")?;
let media_type = content_type.split(';').next().unwrap_or_default().trim();
if !media_type.eq_ignore_ascii_case("application/pdf") {
    return Err("expected a PDF attachment".into());
}
while let Some(chunk) = stream.next_chunk().await? {
    staging.write_all(&chunk).await?;
}
staging.flush().await?;
# Ok(())
# }
```

Publish the file only after the loop succeeds. Discard partial output on
error. The [download example](../examples/im_stream_download.rs) checks
`MAX_BYTES` against both the advertised total and bytes received, then
renames a temporary file. Dropping the stream cancels the download.

Files start with a 32 MiB range request. A full 200 response is consumed
directly. An initial 400 or 416 triggers one full request. Images always
use a full request. The SDK owns `Range`, `If-Range`, `Accept-Encoding`
and DPoP proofs and rejects redirects. Successful JSON attachments are
delivered as bytes. Use `get_stream_by_query` for a single HTTP response
with custom ranges or raw headers.

Each 206 must start at the next undelivered byte and agree with the total
length. The SDK pins a strong ETag once observed. Without one, continuation
relies on IM resource keys identifying immutable content. If the server
switches to 200, the stream checks the representation and skips the prefix
already delivered. A full response without a known size relies on HTTP EOF.

Only interrupted 206 bodies can resume. With `get_complete_stream_by_query`
or default options, each part uses the client’s `max_attempts` limit, including
the initial attempt. With `max_resume_attempts(n)`, all parts share a limit
of `n` extra range fetches after interruptions. Zero disables recovery.
Moving to the next range after a complete part costs no resume attempts.

Both modes allow at most three consecutive resumes and three seconds of
cumulative retry delay. The response limit is four times the expected
number of ranges, with a minimum of 64. Each HTTP request keeps the
client’s retry, authentication and token refresh policies. Download
options do not affect message sends or other downloads.

## Searching visible chats

Use `client.im_v2().chat().search(&query, option)` for one page with a user
or tenant token and `im:chat:read`. This POST read uses the configured retry
policy and makes no follow-up lookups. The v1 GET at `client.im().chat.search`
remains available for keyword searches.

Supply a keyword of up to 50 Unicode characters, 1–50 member IDs, or both.
Omit `query` to search by members alone. Use `ou_` IDs by default. The SDK
passes keywords unchanged and sends explicit `false` filters. Set
`page_size` to 1–100 or omit it to use the service default.
`ChatSearchMode::Group` and `ChatSearchMode::Topic` send `default` and
`thread` respectively. The response preserves the server's `chat_mode`.

Use `search_pages` to step through results. This example reads at most
three pages and returns a cursor for resuming with the same filters and
identity. Each page retains its own `notice`, including when a later
page omits it.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::im::UserIds;
use larksuite_oapi_sdk_rs::service::im::v2::{
    ChatSearchMode, ChatSearchSorter, SearchChatV2Query,
};

# async fn search(client: &LarkClient, option: &RequestOption, resume: Option<&str>) -> Result<Option<String>, LarkError> {
let members = ["ou_member".parse()?];
let mut query = SearchChatV2Query::new()
    .member_ids(UserIds::OpenId(&members))
    .chat_modes(&[ChatSearchMode::Topic])
    .sorter(ChatSearchSorter::UpdateTimeDesc)
    .page_size(20);
if let Some(token) = resume {
    query = query.page_token(token);
}

let mut pages = client.im_v2().chat().search_pages(query, option);
for _ in 0..3 {
    let Some(page) = pages.next().await? else { break };
    let Some(data) = page.data else { continue };
    if data.notice.is_some() {
        eprintln!("Check the search notice for incomplete results");
    }
    let ids: Vec<_> = data.items.iter().flatten()
        .filter_map(|item| item.meta_data.as_ref()?.chat_id.valid())
        .collect();
    println!("Found {} chat IDs", ids.len());
}
Ok(pages.next_page_token().map(str::to_owned))
# }
```

An empty page can still have a continuation. While `has_more` is true,
the SDK prefers a nonempty `page_token`, falling back to `next_page_token`.
A missing or repeated cursor stops traversal with an error. A failed fetch
leaves the cursor available for retry. Treat result snippets, member IDs
and cursors as private.

## Searching messages

Use `message.search(&query, option)` to read one IM v1 page with a user or
tenant token and `search:message`. An empty keyword allows a filter-only
search. For time filters, pass ISO 8601 strings with offsets. The service
interprets the time range and determines the default page size.

Use `search_pages` to request one page per `next().await`. Check each
page's `notice` for truncated queries or incomplete results. An empty page
can still have a continuation. While `has_more` is true, the SDK uses
`page_token` first, then `next_page_token` if the first is missing or empty.
A missing or repeated cursor ends the traversal with an error. A failed
request leaves the same cursor available for retry.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::im::{MgetMessageQuery, SearchMessageQuery};

# async fn search(client: &LarkClient, option: &RequestOption, resume: Option<&str>) -> Result<Option<String>, LarkError> {
let im = client.im();
let chats = ["oc_team".parse()?];
let query = SearchMessageQuery::new("release")
    .chat_ids(&chats)
    .page(PageQuery::new().page_size(15).page_token(resume));
let mut pages = im.message.search_pages(query, option);
for _ in 0..3 {
    let Some(page) = pages.next().await? else { break };
    let Some(data) = page.data else { continue };
    if data.notice.is_some() {
        eprintln!("Check the search notice before relying on these results");
    }
    let ids: Vec<_> = data.items.iter().flatten()
        .filter_map(|item| item.meta_data.as_ref()?.message_id.valid())
        .collect();
    for batch in ids.chunks(50) {
        let lookup = MgetMessageQuery::new(batch.iter().copied().cloned())?;
        let messages = im.message.mget(&lookup, option).await?;
        let count = messages.data.and_then(|data| data.items).unwrap_or_default().len();
        println!("Read {count} messages");
    }
}
// Save this cursor with the same identity, keyword and filters.
Ok(pages.next_page_token().map(str::to_owned))
# }
```

Search returns metadata. Request message content or chat details explicitly
with [message.mget and chat.batch_query](#reading-messages-and-chats-in-batches).
Search and reaction batch reads both use normal retries and
[sensitive diagnostics](api-errors.md#sensitive-requests).

## Reading reactions in batches

Use `message_reaction.batch_query` with a user or tenant token and
`im:message.reactions:read`. Each request accepts 1–20 queries. The server
defaults to ten reactions per message. Match details, counts and failures
by message ID. A missing result or failed lookup does not imply zero reactions.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::im::{BatchMessageReactionsQuery, MessageReactionQuery};

# async fn reactions(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let im = client.im();
let first = "om_first".parse()?;
let second = "om_second".parse()?;
let query = BatchMessageReactionsQuery::new([
    MessageReactionQuery::new(&first),
    MessageReactionQuery::new(&second).page_token("second_message_cursor"),
])?;
let response = im.message_reaction.batch_query(&query, option).await?;
if let Some(data) = response.data {
    let failures = data.fail_msg_reaction_details.unwrap_or_default();
    println!("{} messages could not be read", failures.len());
    let pending: Vec<_> = data.success_msg_reaction_details.iter().flatten()
        .filter(|detail| detail.has_more == Some(true))
        .filter_map(|detail| {
            let id = detail.message_id.valid()?;
            let token = detail.page_token.as_deref()?;
            Some(MessageReactionQuery::new(id).page_token(token))
        })
        .collect();
    if !pending.is_empty() {
        let next = BatchMessageReactionsQuery::new(pending)?;
        let _second_page = im.message_reaction.batch_query(&next, option).await?;
        // Inspect each collection on this page as well.
    }
}
# Ok(())
# }
```

## Reading messages and chats in batches

After a search or a feed lookup, use `message.mget` for message IDs and
`chat.batch_query` for chat IDs. Each call accepts 1–50 IDs, including
duplicates. Split larger inputs with `chunks(50)`. Match results by ID
because the server can omit items or return them in a different order.
The SDK does not fetch replies, reactions or attachments as part of either
read. Both use the client's normal retry policy.

Use a user or tenant token with access to the requested conversations.
The [official CLI](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/im/im_messages_mget.go#L20-L28)
lists `im:message:readonly` and identity-specific message permissions.
Chat lookup uses `im:chat:read` and returns user identifiers as open IDs.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::im::{BatchQueryChatReqBody, MgetMessageQuery};

# async fn lookup(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let im = client.im();
let query = MgetMessageQuery::new(["om_first".parse()?, "om_second".parse()?])?
    .with_sender_name(true)
    .raw_card_content(true);
let messages = im.message.mget(&query, option).await?;
let items: Vec<_> = query.matches(&messages)?.filter_map(|(_, result)| match result {
    larksuite_oapi_sdk_rs::service::im::MessageMatch::Found(item) => Some(item),
    _ => None,
}).collect();
let chat_ids: std::collections::BTreeSet<_> =
    items.iter().filter_map(|item| item.chat_id.valid()).cloned().collect();
if !chat_ids.is_empty() {
    let body = BatchQueryChatReqBody::new(chat_ids)?;
    let chats = im.chat.batch_query(&body, option).await?;
    for chat in chats.data.and_then(|data| data.items).unwrap_or_default() {
        let Some(id) = chat.chat_id.valid() else { continue };
        let related = items.iter().filter(|item| item.chat_id.valid() == Some(id)).count();
        println!("Matched {related} messages in this chat");
    }
}
# Ok(())
# }
```

`query.matches(&messages)?` returns one result per requested ID in input
order, including repeats. It distinguishes missing, duplicate, enclosed and
deleted messages. The response can contain extra items. For a scoped
lookup, check `messages.resolve(reference)?` before using the body.
Batch lookup follows the [CLI's raw card query](https://github.com/larksuite/cli/blob/7beffb086d7fa3c5b843d8affa7c089f49cfc65e/shortcuts/im/helpers.go#L77).
`raw_card_content(false)` leaves the format unspecified.

Message lists and both batch reads use [sensitive diagnostics](api-errors.md#sensitive-requests).
Server error text is redacted. Use the platform code and diagnostic ID.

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
let chat = "oc_example".parse()?;
let query = ListChatMembersQuery::new(&chat)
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

## Personal flags

Use `client.im().flags()` with a user access token. Reading requires
`im:feed.flag:read`. Creating or canceling a flag requires
`im:feed.flag:write`. These flags belong to the user and are independent of
chat pins.

`list` reads one page of 1–50 entries (default 50). The SDK sends an empty
`page_token` on the first request. A page can contain only cancellations.
Check `next_page_token()` even when `flag_items` is empty. The response keeps
`delete_flag_items` and any inline `messages`. No extra message or chat
lookups are made.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::im::FlagTarget;

# async fn example(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let flags = client.im().flags();
let page = PageQuery::new().page_size(20);
let first = flags.list(page, option).await?;
if let Some(cursor) = first.data.as_ref().and_then(|data| data.next_page_token()) {
    let second = flags.list(page.page_token(cursor), option).await?;
}
flags.create(FlagTarget::Message(&"om_example".parse()?), option).await?;
# Ok(())
# }
```

Use `FlagTarget::TopicThread` for a topic-style chat and
`FlagTarget::MessageThread` for a regular chat. Both take the root message's
`om_` ID. Pass the same target to `cancel` to remove only that flag.
Each write is attempted once. If a timeout leaves the outcome uncertain,
check the user's flags before sending another write.

## Feed shortcuts

Use `client.im_v2().feed_shortcuts()` with a user access token.
`list(None, option)` requires `im:feed.shortcut:read` and omits the first
cursor. Pass the returned `next_page_token()` to the next call. A change to
the list can invalidate its cursor. The SDK returns the error so the caller
can decide whether to restart. It never fetches chat details automatically.

`create` and `remove` require `im:feed.shortcut:write`. Each sends a single
request for up to ten distinct `oc_` chat IDs, preserving first-seen order.
Choose `Head` to prepend or `Tail` to append. Check `failed_shortcuts` for both
operations even when the API code is zero. A successful response can also
have null data.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::im::v2::FeedShortcutPosition;

# async fn example(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let shortcuts = client.im_v2().feed_shortcuts();
let result = shortcuts
    .create(&["oc_first".parse()?, "oc_second".parse()?], FeedShortcutPosition::Tail, option)
    .await?;
if let Some(failures) = result.data.and_then(|data| data.failed_shortcuts) {
    for failure in failures {
        eprintln!("Shortcut failure code {:?}", failure.reason);
    }
}
# Ok(())
# }
```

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
