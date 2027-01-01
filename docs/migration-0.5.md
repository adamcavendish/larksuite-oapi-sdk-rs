# Upgrading from 0.4 to 0.5

Version 0.5.0 changes how a bot addresses a message, reads its content and
decides whether a failed write can be repeated. Start with the client and
identifier changes, then move one complete receive and reply path at a time.
The crate name and minimum Rust version (1.95.0) are unchanged.

```toml
[dependencies]
larksuite-oapi-sdk-rs = "0.5.0"
```

Run `cargo check --all-targets` in the application with its normal feature
set. Check the [0.4 upgrade notes](../README.md#migration-from-03) first
when coming from 0.3.

Keep the return value of every consuming setter. `ChannelBuilder`,
`ChannelPolicy`, `GetMessageQuery`, `ListMessageQuery`, `ListMessageIterator`,
`TemplateMessage` and `Toast` now warn when discarded. Chain calls or assign
the result before continuing. This matters in builds that deny warnings.

| What the application needs | Features to enable |
| --- | --- |
| HTTP dispatch, IM requests, byte uploads, downloads, card documents and ordered CardKit updates | None |
| WebSocket delivery with the same dispatcher | `ws` |
| Long messages, text edits with throttling, file and URL sources, duration inference or a buffered CardKit stream | `messaging` |
| Both of the above without channel policy | `messaging` and `ws` |
| Bot identity, admission, duplicate detection and observers | `channel` enables `messaging` and `ws` |
| Axum adapter | Add `axum` to any of these combinations |

## Reply to the trigger and read the quote separately

Suppose two people quote the same alert in a group. The application wants
to answer each question in its own topic. Each question supplies a different
reply destination. The shared parent supplies the context to read. Check
the receiving tenant and the participant's permissions in the application
before calling this function. It uses only the default feature set.

```rust,no_run
use larksuite_oapi_sdk_rs::events::im::P2MessageReceiveV1;
use larksuite_oapi_sdk_rs::service::im::{
    Destination, MessageCardFormat, MessageReceipt, MessageReference,
    OutboundContent, SendMessage,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn answer_question(
    client: &LarkClient,
    event: &P2MessageReceiveV1,
    key: &str,
    option: &RequestOption,
) -> Result<MessageReceipt, LarkError> {
    let trigger = event.message.decode()?;
    let ids = trigger.identifiers();
    let chat = ids.chat_id().ok_or_else(|| LarkError::missing_parameter("chat_id"))?;
    let parent = ids.parent_id().ok_or_else(|| LarkError::missing_parameter("parent_id"))?;
    let reference = MessageReference::new(parent).in_chat(chat);
    let query = reference.query().card_format(MessageCardFormat::Raw);
    let messages = client.im().message;
    let history = messages.get_by_query(&query, option).await?;
    let alert = history.resolve(reference)?.decode()?;
    let answer = if alert.content().text().is_empty() {
        "This alert has no text preview."
    } else {
        "I will check the alert."
    };

    let request = SendMessage::new(
        Destination::reply_in_thread(trigger.message_id()),
        OutboundContent::text(answer),
    ).expect_chat(chat).uuid(key);
    messages.send(&request, option).await
}
```

Use one key per answer. Save `receipt.message_id()` and the actual
`thread_id()`, `parent_id()` and `root_id()` when present. The platform
can report the topic root as the parent. Keep the triggering ID separately.
A missing thread stays missing. Check the returned scope before reusing any
topic. Never key a conversation solely by the shared reference.

## Parse IDs at the application boundary

| 0.4 | 0.5 |
| --- | --- |
| Bare strings for paths, recipients or resources | Parse `id::MessageId`, `ChatId`, `ThreadId`, `DocumentId`, `ReactionId`, `ImageKey` or `FileKey`. Pass the unescaped ID by reference where requested. |
| Aggregate `events::*::UserId` or `service::im::UserId` | Use `id::UserIdentity` for the three independent incoming fields. Use `events::common::UserIdentityList` in place of `UserIdList`. `id::UserId` now means a single tenant-local identifier. |
| REST `service::im::{Sender, Mention}` accessors that assumed an ID kind | Call `identity()?` and match `Some(ActorId::…)` or `None`. Use `PersonId` for a chosen user namespace and `UserIdType` for response filters. Keep the raw discriminator for unfamiliar actors. |
| Event `events::im::{MessageSender, Mention}` accessors | Keep using `open_id()`, `user_id()` and `union_id()`. Each now returns an optional reference to the corresponding typed ID. |
| Urgent recipient fields and `ReadStatusMessageReqBody::new(strings)` | Use `UrgentMessageReqBody::new(UserIds::…)?` with one borrowed namespace, or `ReadStatusMessageReqBody::new(ids)?` with owned message IDs. Read status preserves the original ID without trimming spaces. |
| `docx().document.raw_content` returning an envelope | Pass `&DocumentId` and read the returned `String`. Use `raw_content_response_by_query` for HTTP metadata. Empty text is valid. Missing content is an error. |

`UrgentMessageReqBody<'a>` now borrows its recipients, implements `Copy`
and has no empty default. A closure that previously consumed its body may
now borrow it. Use `move` to capture a copy and keep the underlying IDs
alive while the closure uses them.

An outgoing ID serializes to the original JSON string. Incoming `ReceivedId<T>`
retains malformed wire values until checked. Absent and null fields both
mean missing. `identifiers()?` validates the chosen message and any supplied
relationships. `valid()` borrows a usable ID. A typed value alone cannot
establish which tenant or conversation owns it. See [identifiers](identifiers.md)
for required prefixes on specific operations and compile-time examples.

## Replace the outgoing wrappers

`client.channel_messaging()`, `ChannelMessaging` and the send, edit,
upload, download and fallback methods on `Channel` have been removed.
The ordinary IM resource handles single operations. Use an explicit raw
request for an unsupported wire format. The [request policy](im-chat-and-feed-groups.md#request-policy)
also applies to raw calls and the [Go compatibility bridge](go-compatibility.md)
where those routes exist.

Review existing requests even if they still compile. The IM, CardKit,
Docx raw content and application scope routes in that table check the
credentials and file modes before token acquisition. Remove any global
or per-request `Authorization` override, app access token and query or
fragment on the base URL. Select a supported user or tenant identity.
An IM delivery with `send_mode` needs a user token. Reserve `file_upload`
for uploads and `file_download` for downloads. Writes in the table do
not follow redirects.

| 0.4 | 0.5 |
| --- | --- |
| `SendInput`, `SendTarget`, `ReceiveIdType` and optional message fields | Combine one `Destination` and one `OutboundContent` in `SendMessage::new`. Use `Destination::Create(Recipient::…)`, `reply`, `reply_normally` or `reply_in_thread`. |
| `message.create` and `message.reply` with separate request bodies | Call `message.send(&request, option)`. `MessageReceipt` replaces `SendResult` and the create, reply and single-forward envelopes. Read `data()` or `api_resp()` if needed. |
| `ForwardMessageReqBody`, `ForwardThreadReqBody` and `MergeForwardMessageReqBody` | Pass the source, `ForwardTarget::Recipient` or `ForwardTarget::Thread`, optional UUID and options to `message.forward`, `thread.forward` or `message.merge_forward`. Inspect the merged response's invalid IDs even on success. |
| `UpdateMessageReqBody` and `PatchMessageReqBody` | Pass `EditableContent` to `message.update` or a `PatchableCard` to `message.patch`. Edits and recalls accept empty success responses. |
| Reaction create request and response wrappers | Use `ReactionType::new(name)?` and retain the reaction receipt's `message_id()` and `reaction_id()` for deletion. |
| `UploadInput`, `UploadResult`, `MediaKind` or `ChannelResource` | Call `im.upload` with a `MediaUpload` and one `UploadSource`. Reuse the returned `Attachment` via `OutboundContent::attachment`. Path, file and URL reads require `messaging`. |
| `FormDataValue::File` with a `Vec<u8>` | Use `data: bytes.into()` for the new `bytes::Bytes` field. `FormDataBuilder::file` still accepts a vector. |
| Resource key plus a type string | Use `GetMessageResourceDownloadQuery::file` or `::image`. With a received attachment use `if let Some(query) = attachment.download(message_id) { … }`. A sticker returns `None`. Choose `get_complete_stream_by_query` or `get_complete_stream_with_options`. |
| `text_content`, `split_text` and `split_markdown` | Choose `OutboundContent::text` for one message or prepare a `messaging::LongMessage` and inspect its `parts()`. |
| `send_markdown_chunks`, which sent plain text | Choose `LongMessage::text` to preserve text delivery. `LongMessage::markdown` sends real posts. Only the first part carries the title and mentions. |
| `channel::StreamUpdate` and `flush_stream_text` | Use `messaging::StreamUpdate` and handle failures from `push`, `flush` and `finish`. |

One send never uploads, splits, changes format or moves a failed reply to
the main chat. The sender checks UTF-8 bytes after both layers of JSON
encoding. Text requests allow 150 KiB and posts and cards allow 30 KiB.
Template expansion and styling can add server-side overhead. Use
[long messages](long-messages.md) for explicit splitting, progress and
reconciliation. If you cancel an in-flight part, `send_next` returns
`IllegalParam` with `ParameterKind::Conflict` on `part` until you confirm
the outcome. `start_thread` additionally requires the first receipt to
confirm the chat and later receipts to confirm both chat and root.

Complete [attachment downloads](im-chat-and-feed-groups.md#downloading-message-attachments)
expose the response content type and a separate resume budget. Set
`CompleteDownloadOptions::default().max_resume_attempts(0)` to disable
interrupted HTTP 206 recovery. Normal range progression and per-request
attempts have independent limits. Call `collect_limited(max_bytes)` before
the first `next_chunk()` to buffer through verified EOF. The application
authorizes file paths and remote origins and decides how to handle bytes.
A received file key can fail when sent by another owner. Re-upload only
with permission and reuse that upload's key after a failed send.

## Read history and incoming content

| 0.4 | 0.5 |
| --- | --- |
| `GetMessageQuery::new(str)`, `ListMessageQuery::new(kind, id)` and positional list arguments | Use `GetMessageQuery::new(&message)`, `ListMessageQuery::chat(&chat)` or `::thread(&topic)`. Call `list(MessageContainer::Chat(&chat), option)` or `list_by_query(&query, option)`. |
| `sort_type`, `start_time` and `end_time` | Use `order(MessageOrder::…)`. Chat history accepts Unix seconds via `start_time_seconds` and `end_time_seconds`. `HistoryWindow` takes milliseconds. Filter rounded results with `contains`. Thread queries reject time bounds. |
| `raw_card_content` switch | Use `card_format(MessageCardFormat::Raw)` for the CLI representation or `Original` for a sent document on get and list. Omitting it requests the received representation. Batch reads keep `raw_card_content(true)` and support `query.matches(&response)?`. |
| Iterator `next(&option)` and `page_token` setter | Create `list_by_iterator(query, &option)` or `list_pages(query, &option)` and call `next().await`. The traversal borrows one set of request options. To resume, set `ListMessageQuery::page_token` on a fresh query with the same filters and identity. Save a page cursor only after consuming that page. |
| Writing query fields directly | Use the query constructors and consuming setters such as `user_id_type`, `page_size` and `with_sender_name`. Keep the original parameters in application state if needed later. |
| Indexing the first returned message | Supply an exact `MessageReference` and use `resolve`. Add `in_chat` or `in_thread` for required scope. Expand merged forwards with `expand_forward` and `ForwardOptions`. |
| `body.content.as_deref()` and plain message fields | Use `body.content()` on REST messages. REST `msg_type` and P2 and channel `content` use `MessageField`. Inspect `as_str()`, `is_missing()` and `invalid_value()` for diagnostics. |
| Parsing event strings or `Message.body` again in each handler | Use `decode()` or `decode_with(&options)` on a P2 message or history item. Use `decode_content(&options)` when only the body is needed and the message ID may be invalid. |

Omit an unset cursor and page size. An empty token, a size outside 1–50,
negative or inverted time bounds and chat-only filters on a thread now
fail before I/O. [History traversal](im-chat-and-feed-groups.md#reading-chat-and-thread-history)
reports missing data and missing or repeated continuation tokens when
the service promises another page.

An item iterator stops at the first empty page. Use `list_pages` to follow
a continuation even when that page contains no messages. A page cursor
can skip buffered items if you abandon an item iterator partway through.

Deserializing a page can now succeed with a non-string message type or
content, or a malformed body. Check each item you use with `decode()`.
`MessageBody` retains the original JSON, including unknown fields. Its
default serializes as `null` instead of `{}`. `P2MessageReceiveV1` omits missing
root, parent, thread and content fields when serialized. For old events
that stored absent relationships as empty strings, `identifiers()?` treats
those optional relationships as absent.

Legacy `P1MessageReceiveV1` has separate text fields. Use its
`open_message_id.require()?` for an IM message ID. Its `message_id`,
`root_id` and `parent_id` remain legacy strings.

Decoding preserves raw text for unknown formats and reports a typed
`message_content_error()` for damaged known content. A received card
may contain a nested `json_card`. Reading it performs no network I/O.
Explicitly request history and attachments only after checking access.
See the [content guide](im-chat-and-feed-groups.md#reading-received-messages)
for language preference, rendering limits and the distinction between
a readable preview and a sendable document.

## Validate cards and handle actions

- Move unversioned `MessageCard` and `card::Card` builders and the `div`,
  `md`, `hr` and `button` helpers to the [1.0 builder equivalents](cards.md#migrate-10-builders).
  Prefer constructors over literals. A 1.0 card now has an optional `schema`
  and columns carry `tag`. Add `"tag":"img"` to saved 1.0 note images
  that lack it. `v1::Extra` is an alias of `v1::ActionComponent`.
  The 1.0 root, configuration and many elements now reject unknown fields.
  Drop the old `v1::ValidationError::HeaderTagLocalizationConflict` arm.
  Match `UnknownTableRowColumn` by row and handle new validation categories
  with a wildcard. Use `card::CardValidationError<E>` for shared code or
  the concrete `card::v2::CardValidationError` for 2.0. Include `..` when
  destructuring either the error or its `ValidationDiagnostic`.
- Check saved 2.0 drafts before reading them back. Supply `body.elements`
  explicitly, including `[]` for an empty body. A component's `tag` must
  match its type even when decoding the component on its own.
  `v2::Input::unnamed()` now omits `name` instead of emitting `null`.
- Validate a draft once with `card::v1::CardDocument::new` or
  `card::v2::CardDocument::new`. `SendReadyCard` is sealed and requires
  serialization. Replace `dyn SendReadyCard` with a generic parameter or
  build `OutboundContent::card(&document)?` at the decision point.
  `PatchableCard` restricts shared IM edits. Use `TemplateMessage<T>` for
  published templates and `CardEntityMessage` for a CardKit entity.
- Change `TemplateMessage::new("tpl")?` to `TemplateMessage::new("tpl".parse()?)`.
  [Template variables](cards.md#send-a-published-template) are serialized
  once when bound. Bind again after changing the source values. Blank
  variable names and version names fail validation.
- Replace the channel's flat projection with `CardActionTriggerRequest`.
  This struct is non-exhaustive. Read operator IDs from `operator` and
  message and chat IDs from `context`. For the old `action_tag`,
  `action_name` and `action_value` fields, use `tag()?`, `name()?` and
  `value()` on the action. All three nested objects are optional. Legacy HTTP
  `CardAction.action` is now optional too. Use `into_trigger()` to share
  the same handler logic. Check `ReceivedId` fields before using IDs. The
  actor's tenant can differ from `request.app_tenant_key`. Check optional
  `host` and `delivery_type` fields. The optional `CardActionToken` is a
  credential. Keep it private.
- For `v2::Behavior::callback_typed`, encode a business action as an
  object. A unit variant normally serializes as a string. Use an
  [internally tagged enum](cards.md#decode-actions-and-forms) instead.
  Version 2.0 limits `open_url` to buttons and interactive containers.
  Version 1.0 and received actions can carry strings or objects. Borrow the
  original fields via `action.value()` and `action.form_value()` or call
  `decode_value` and `decode_form` separately. Use `action.checked()?`
  to distinguish absence from `false`. Authorize the actor and check the
  revision before committing the action.
- `CallbackAction` now preserves unknown keys, explicit nulls and omissions.
  The 0.4 serializer filled missing fields with defaults such as
  `checked: false` and empty value and form objects. A stored default
  cannot prove that a user unchecked a control or submitted a form.
  Use the original event or a versioned record with presence information.
- Return `CardActionTriggerResponse::acknowledge()` with an optional
  `Toast::new(text)?.level(ToastLevel::Success)` or `Toast::localized`.
  `level` replaces `toast_type`. `Toast` fields are private. `Toast` and
  `CallbackCard` no longer have empty defaults. Replace `TemplateCard`
  and arbitrary replacements with `CallbackCard::template`
  or `::raw(&document)`. Use `CardActionHandler::new` with
  `LegacyCardActionResponse` for the legacy flat protocol. The explicit
  `new_json`, `new_raw` and `new_custom` entry points handle other response
  shapes. See [callback contracts](events-and-channels.md#card-action-callbacks)
  for the changed handler aliases. Run modern and legacy HTTP card handlers
  with the Tokio time driver enabled. Authentication, decoding, observers
  and the responder share a three-second deadline. A timeout drops a pending
  handler without undoing its side effects. This deadline applies only to
  card actions. Ordinary events and URL previews have their own lifecycles.
- Handle a missing `URLPreviewGetRequest.host`, `context.url` or
  `context.preview_token`. Pass an `ImageKey` for an inline image.
  `Toast`, `CallbackCard`, `CardActionTriggerResponse` and
  `URLPreviewGetResponse` support serialization only. Store application
  records separately and construct the response when replying.

### Resume a CardKit write

Read `card_id()?` or `instance_id()?` on the create response. Use
`&CardId`, `&ElementId` and `&InstanceId` in paths and `TemplateId` for
template references. The eight ordered operations on an existing card
and its elements require `UpdateSequence`, accept an optional
`IdempotencyKey` and have no empty body default. Element deletion takes
its body directly. Remove `delete_with_body` and `with_body`. All eight
response names now alias `CardKitMutationResp`. Combine any separate
trait implementations. Creating a card and creating or updating a template
instance use neither sequence nor UUID. Their request bodies still implement
`Default`, but sending an empty body fails locally.

Replace a borrowed session from `cardkit_cards()` with
`CardKitUpdateSession::new`. Call `bind_owner` before saving a checkpoint.
Use `::resume` only when the next sequence is known and nothing is pending.
The [mutation table](cards.md#upgrading-cardkit-calls-from-04) maps immediate
operations to `prepare_*` and `submit`. Every prepared update requires a key.

Persist the prepared operation before submission with its owner, original key
and sequence. A restored pending operation requires reconciliation. Advance
only after confirmation. Avoid recreating the entity after an uncertain IM
send. With `messaging`, `CardDelivery` keeps the receipt and session together.
The session and stream own their state and no longer take lifetime arguments.
Replace the immediate `CardContentStream::replace` call with `push` to
buffer a complete snapshot in memory. To send it, call `prepare_flush`,
save the stream and call `flush`. To finish, call `prepare_finish`,
save the stream and persist the result of each `finish_step`.
Inspect `stream.delivery().updates()` for the session and call
`next_sequence()` on that session. The stream's final content and
stream shutdown are separate writes. See [checkpointing](cards.md#deliver-and-finish-a-streaming-card)
for single-writer requirements, explicit retries and lifetime limits.

## Update channel policy and stored events

`channel` now requires the feature of the same name. `Channel` owns its
client and has no lifetime parameter. `build()?` reports registration conflicts.
Use `on_card_action` to observe and either `respond_to_card_action` or a
previously registered dispatcher callback to reply. Registering both
responders is a conflict. Handlers and observers share events through
`Arc`. Borrow the full trigger with `NormalizedCardAction::as_request()`.
Remove `from_request`. Replace `NormalizedMessage.text` and `resources`
with `decode_content` and the decoded body's `text()` and `attachments()`.

`ChannelEvent` and `NormalizedCardAction` no longer implement `Serialize`
or `Deserialize`. For queues or audit logs, define a versioned application
record. Preserve the event ID, receiving tenant, verified actor and target
needed for authorization and deduplication. Exclude the delayed-update
token. The wire request can serialize that credential and omits dispatch
metadata such as the event ID and receiving tenant. Migrate old flattened
events with their original schema before accepting them as new work.

- `NormalizedMessage::from_event(event)?` checks IDs and can fail. A bare
  conversion has no receiving context. Admission resolves mention flags.
- Supply the receiving tenant to `accept_message`, `remember_bot_identity`,
  `allow_sender` and `allow_dm_sender`. A local user ID also requires the
  sender's tenant to match. Use typed `ChatId` for the group list.
  Handle `remember_bot_identity(tenant, bot)?` errors. A call to
  `get_bot_identity` now fails without `RequestOption.tenant_key`.
  `BotIdentityCacheConfig` adds `capacity` and `max_stale`. Stale fallback
  is disabled by default.
- `remember_bot_identity` now pins an identity until replaced. Pins use
  cache capacity and never expire or refresh automatically. To warm the
  [refreshable cache](events-and-channels.md#identity-and-admission),
  use `get_bot_identity` with the receiving tenant instead.
- Check the `context` of admitted messages, reactions, membership changes
  and rejections. Messages retain `upper_message_id` and `sync_to_chat_info`.
  Both senders and mentions carry `is_agent`. Membership retains localized
  names in `i18n_names`. `RejectEvent` and `RejectReason` are non-exhaustive.
  `event_key` is an `Option<MessageId>`.
  Use `reason` in place of `detail`. Match by variant, never by numeric
  discriminant. The membership, message and reaction payloads changed, so
  version any serialized application records before reading old events.
- A missing agent flag differs from `false`. Other bots and agent employees
  require explicit policy choices. Unknown sender and chat types are rejected.
  The default age limit requires a valid creation timestamp. A group mention
  requires matching structured and visible evidence.
- [Automatic delivery](events-and-channels.md#inbound-message-delivery)
  records an admitted message after every handler and observer succeeds.
  A policy rejection is final before rejection observers run. Manual
  admission records acceptance or policy rejection immediately. A missing
  tenant or unavailable identity leaves the ID free. Preserve idempotency
  across restarts and multiple processes. An error ACK cannot guarantee
  redelivery.

## Revisit retries and error matches

```rust
use larksuite_oapi_sdk_rs::LarkClient;

let client = LarkClient::builder("app", "secret").max_attempts(1).build()?;
assert_eq!(client.config().max_attempts(), 1);
# Ok::<(), larksuite_oapi_sdk_rs::LarkError>(())
```

- Rename `max_retries(n)` to `max_attempts(n)` on the builder and the
  corresponding configuration getter. Keep positive values unchanged.
  The first resource request counts. The default is two. In 0.4, zero
  skipped requests governed by that setting and returned `MaxRetries`,
  while single-attempt routes could still send. Zero now fails at client
  construction. Use one for a single attempt or skip the call explicitly.
  A route that permits only one submission retains that limit.
- IM create, reply and forward requests need a valid UUID to be eligible for
  automatic retry. Keep the same target, identity and content within the
  platform's one-hour deduplication window. IM uploads and CardKit writes
  make at most one attempt. Check `submission_state()` on the outer error
  before deciding to retry. `is_retryable()` alone cannot establish whether
  a repeat write is safe. Reconcile `Unconfirmed` and `InvalidReceipt`,
  including a successful send response missing its ID.
- On IM create, reply, message forward, merged forward and thread forward,
  SDK envelope decoding treats `230049` as an unconfirmed submission.
  `raw_request` returns the response bytes and `ApiResp::check_status`
  checks only HTTP status. Use `raw_request_typed` with the default JSON
  mode to decode a standard platform envelope with request context.
- Leave `RequestOption::file_download` off for service methods using the
  shared REST JSON decoder, including both `JsonResp` methods on the
  [Go bridge](go-compatibility.md#raw-requests-and-the-go-bridge). They
  now reject this option before sending the request. Use a dedicated
  download method such as `client.spark().app_storage.download_by_query`.
  On routes with the standard retry and redirect policy,
  `raw_request_typed` in file mode still skips decoding. Its synthetic
  zero code cannot confirm HTTP or business success. Check
  [the response status](api-errors.md#typed-and-raw-responses) before
  using the bytes.
- Operations returning `EmptyResp` or `EmptyRespV2` accept a zero-byte 2xx
  response. Examples include deleting a Directory employee or an OKR
  progress record. Nonempty responses still require a valid envelope.
  In Base, `role().delete` and `set_advanced_permissions` also check
  [nested business errors](base-v3-management.md#roles-and-advanced-permissions)
  when a body is present. For responses with required data use `into_data()?`
  to distinguish a missing or null value from a present empty one.
- On sensitive routes a successful response with a `code_error: CodeError`
  field now uses `CodeError::default()`, including the envelope returned by
  `raw_request_typed`. Responses with `code_error: Option<CodeError>`
  continue to return `None` on success. Stop relying on a success message
  or nested diagnostics in those fields. Read the returned data and HTTP
  metadata in `ApiResp`. Its original bytes can contain private data.
- Replace dependency downcasts and string matches with SDK
  [error accessors](api-errors.md#migrating-from-04). Use `status()`,
  `api_code()` and `log_id()` independently. These accessors and `cause()`
  describe the final cause. Inspect `Unconfirmed { prior, source }` for an
  earlier uncertain attempt. `LarkError`, `DPoPError` and
  validation errors are non-exhaustive. Match
  `MessageResourceDownloadFailure::ByteLimit { max_bytes }` and the other
  cases explicitly. The enum can no longer be cast to an integer. OAuth
  rejections expose a structured reason and diagnostics. Avoid persisting
  raw messages and secrets.
- `OffsetDPoPClock` construction and adjustment, the inherent
  `MemoryDPoPKeyStore::load_or_generate`, key import, binding construction
  and proof generation now return `LarkError` on failure. Inspect
  `error.dpop()`. The `DPoPClock` and `DPoPKeyStore` provider traits,
  including `DPoPKeyStore::load_or_generate`, still use `DPoPError`.
  Its `Clock`, `KeyStore` and `InvalidUrl` variants no longer take strings.
- `CodeError` and `WebhookCredentialsError` are non-exhaustive. Construct
  business errors with `CodeError::new`. Deserializing the platform error
  envelope cannot reconstruct local status or submission history. Return
  `WebhookCredentialsError::default()` for a failed credential lookup.
  Review [provider contracts](api-errors.md#validators-and-provider-contracts)
  if implementing a credential, clock or key provider.
- Review any logging that relied on `Debug` output. Request options, raw
  HTTP and webhook envelopes, token exchanges and download wrappers now
  omit sensitive fields. Read the status, code and diagnostic ID explicitly.
  The data and serialization contracts are unchanged by this formatting
  change. Treat successful payloads and extracted fields as private. See
  [sensitive requests](api-errors.md#sensitive-requests).
- For [application scope checks](application-scopes.md),
  `ListScopeRespData.scopes` changed from `Vec<Scope>` to `Option<Vec<Scope>>`.
  `scopes.iter().count()` still compiles but counts lists, returning one
  even for `Some(vec![])`. Match `scopes.as_deref()` to inspect the list,
  or call `grants()?.check_many` with explicit identities. Missing data,
  an empty list and an unknown status have different meanings. A listed
  grant cannot establish access to an individual document or chat.
