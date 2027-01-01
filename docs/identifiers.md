# Typed identifiers

Parse a value once when reading configuration, accepting a CLI argument or
loading a database record. An identifier serializes as its original JSON
string. Deserialization runs the same checks as `FromStr` and
`TryFrom<String>`. Use `as_str()` to borrow the exact value and
`into_string()` to take ownership.

```rust
use larksuite_oapi_sdk_rs::id::MessageId;
# fn main() -> Result<(), Box<dyn std::error::Error>> {
let id: MessageId = "om_a/b%20中文".parse()?;
let json = serde_json::to_string(&id)?;
assert_eq!(serde_json::from_str::<MessageId>(&json)?, id);
assert_eq!(id.into_string(), "om_a/b%20中文");
# Ok(())
# }
```

## Migrating from 0.4

| Previous call or field | Replacement |
| --- | --- |
| `events::common::UserId` or `service::im::UserId` | `id::UserIdentity` stores all three optional user fields. The single tenant-scoped ID is now `id::UserId`. |
| Strings in message, chat and topic operations | Pass `&MessageId`, `&ChatId` and `&ThreadId`. Use `ListMessageQuery::chat` or `ListMessageQuery::thread` to choose the history container. |
| Separate receiver string and receiver type | Choose `Recipient::Chat`, `OpenId`, `UserId`, `UnionId` or `Email`. The body and query share that choice. |
| User ID format filters | Select `UserIdType` on message, reaction and chat queries. Use `UserIds` for search filters and `UrgentMessageReqBody::new` so each list has one namespace. |
| Message lookup and reaction batches | Supply owned message IDs to `MgetMessageQuery::new` and borrow them for `MessageReactionQuery::new`. Delete a reaction with its `ReactionId`. |
| A resource key and a string type | Use `GetMessageResourceDownloadQuery::file` or `::image`. Video, audio and ordinary files use `FileKey`. Covers use `ImageKey`. |
| CardKit IDs | Borrow the ID with `created.card_id()?`. Use `CardId` (up to 20 characters) and `ElementId` for [ordered mutations](cards.md#recover-an-ordered-cardkit-update). A template and its instance have separate `TemplateId` and `InstanceId` types. |
| `docx().document.raw_content` response envelope | Pass a `DocumentId` and receive the plain text directly. Use `raw_content_response_by_query` for access to the response metadata. |

All these types are available with default features. They reject blank
values and the path segments `.` and `..`. Other values keep their
original spaces, case and Unicode. Pass unescaped values to the SDK.
A slash, a percent sign and non-ASCII bytes are encoded once on the path.
[CardKit element IDs](card-protocol.md) start with an ASCII letter and
contain at most 20 ASCII letters, digits or underscores. Some endpoints
enforce additional restrictions. For example, message batch reads require
`om_`, chat batch reads require `oc_`, and IM v2 chat search requires
`ou_` for open IDs. Prefixes never choose a recipient type.

Identifiers redact their values in `Debug`. Keep serialized payloads, raw
responses, opaque cursors and message content out of logs. The caller checks
tenant, application and conversation ownership before using an ID.

## Working with incoming messages

The message in a `P2MessageReceiveV1` event, IM history items and message
response data expose `identifiers()`. This checks the selected ID and the relationships
the platform supplied. Chat, root, parent, thread, enclosing message and
synchronized message references remain separate. A parent never supplies
a missing thread. A legacy `P1MessageReceiveV1` instead exposes
`open_message_id` as a `ReceivedId<MessageId>`.

```rust,no_run
use larksuite_oapi_sdk_rs::events::im::P2MessageReceiveV1;
use larksuite_oapi_sdk_rs::service::im::{Destination, OutboundContent, SendMessage};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn acknowledge(
    client: &LarkClient,
    event: &P2MessageReceiveV1,
    option: &RequestOption,
) -> Result<(), LarkError> {
    let ids = event.message.identifiers()?;
    let messages = client.im().message;
    let _original = messages.get(ids.message_id(), None, option).await?;
    let reply = SendMessage::new(
        Destination::reply(ids.message_id()),
        OutboundContent::text("Received"),
    );
    messages.send(&reply, option).await?;
    Ok(())
}
```

Use `ReceivedId<T>` to inspect individual fields. A missing or null field
has `is_missing() == true`. An empty string remains available through
`invalid_value()`. The `optional()` accessor accepts both forms of absence
and rejects other malformed values. The `require()` accessor requires a valid
ID. This lets an application process valid entries even if one item in a
page contains an unexpected ID.

A sender's `UserIdentity` can contain an open, tenant and union ID at once.
Match the selected namespace explicitly with `PersonId`. In REST responses,
`Sender::identity()` and `Mention::identity()` use the server's
`id_type`. An unknown discriminator yields `ActorId::Unknown` and the raw
pair stays on the record. An application ID and its bot's open ID are
independent. Reaction operators report a category such as `user`, so
pass the same `UserIdType` selected for the request to `Operator::identity`.

The SDK retains JSON values for sender IDs and discriminators that can
change shape, including the search field `MessageSearchMeta::from_id`.
Opaque search index IDs, join request member IDs and tenant keys remain
strings. Use the typed message or chat IDs in the search
metadata for lookups. IDs in unrelated service APIs retain their original
wire representations.

## Reading a Docx document

Use the document ID from returned metadata or parse an external ID.
Omitting `lang` preserves the platform default. An explicit zero stays in the
query. A valid empty document returns `""`. Missing `data` and missing
`data.content` produce distinct errors.

```rust,no_run
use larksuite_oapi_sdk_rs::service::docx::Document;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn read(
    client: &LarkClient,
    metadata: &Document,
    option: &RequestOption,
) -> Result<String, LarkError> {
    let id = metadata.document_id.require()?;
    client.docx().document.raw_content(id, None, option).await
}
```

## Examples of type checking

Each pair uses the same imports and changes one argument. The second call
fails with Rust's type mismatch diagnostic.

### Looking up a message

```rust
use larksuite_oapi_sdk_rs::id::{ChatId, MessageId};
use larksuite_oapi_sdk_rs::service::im::GetMessageQuery;

let chat: ChatId = "oc_team".parse().unwrap();
let message: MessageId = "om_first".parse().unwrap();
let _query = GetMessageQuery::new(&message);
```

```compile_fail,E0308
use larksuite_oapi_sdk_rs::id::{ChatId, MessageId};
use larksuite_oapi_sdk_rs::service::im::GetMessageQuery;

let chat: ChatId = "oc_team".parse().unwrap();
let message: MessageId = "om_first".parse().unwrap();
let _query = GetMessageQuery::new(&chat);
```

### Reading topic history

```rust
use larksuite_oapi_sdk_rs::id::{MessageId, ThreadId};
use larksuite_oapi_sdk_rs::service::im::ListMessageQuery;

let message: MessageId = "om_root".parse().unwrap();
let thread: ThreadId = "omt_thread".parse().unwrap();
let _query = ListMessageQuery::thread(&thread);
```

```compile_fail,E0308
use larksuite_oapi_sdk_rs::id::{MessageId, ThreadId};
use larksuite_oapi_sdk_rs::service::im::ListMessageQuery;

let message: MessageId = "om_root".parse().unwrap();
let thread: ThreadId = "omt_thread".parse().unwrap();
let _query = ListMessageQuery::thread(&message);
```

### Addressing an open ID

```rust
use larksuite_oapi_sdk_rs::id::{OpenId, UnionId};
use larksuite_oapi_sdk_rs::service::im::Recipient;

let open: OpenId = "ou_user".parse().unwrap();
let union: UnionId = "on_user".parse().unwrap();
let _recipient = Recipient::OpenId(open);
```

```compile_fail,E0308
use larksuite_oapi_sdk_rs::id::{OpenId, UnionId};
use larksuite_oapi_sdk_rs::service::im::Recipient;

let open: OpenId = "ou_user".parse().unwrap();
let union: UnionId = "on_user".parse().unwrap();
let _recipient = Recipient::OpenId(union);
```

### Downloading a file

```rust
use larksuite_oapi_sdk_rs::id::{FileKey, ImageKey, MessageId};
use larksuite_oapi_sdk_rs::service::im::GetMessageResourceDownloadQuery;

let message: MessageId = "om_first".parse().unwrap();
let file: FileKey = "file_key".parse().unwrap();
let image: ImageKey = "image_key".parse().unwrap();
let _query = GetMessageResourceDownloadQuery::file(&message, &file);
```

```compile_fail,E0308
use larksuite_oapi_sdk_rs::id::{FileKey, ImageKey, MessageId};
use larksuite_oapi_sdk_rs::service::im::GetMessageResourceDownloadQuery;

let message: MessageId = "om_first".parse().unwrap();
let file: FileKey = "file_key".parse().unwrap();
let image: ImageKey = "image_key".parse().unwrap();
let _query = GetMessageResourceDownloadQuery::file(&message, &image);
```

### Updating a card

```rust
use larksuite_oapi_sdk_rs::id::{CardId, ElementId, MessageId};
use larksuite_oapi_sdk_rs::card::cardkit::UpdateSequence;
use larksuite_oapi_sdk_rs::service::cardkit::{DeleteCardElementQuery, DeleteCardElementReqBody};

let message: MessageId = "om_first".parse().unwrap();
let card: CardId = "card".parse().unwrap();
let element: ElementId = "status".parse().unwrap();
let body = DeleteCardElementReqBody { sequence: UpdateSequence::FIRST, uuid: None };
let _query = DeleteCardElementQuery::new(&card, &element, &body);
```

```compile_fail,E0308
use larksuite_oapi_sdk_rs::id::{CardId, ElementId, MessageId};
use larksuite_oapi_sdk_rs::card::cardkit::UpdateSequence;
use larksuite_oapi_sdk_rs::service::cardkit::{DeleteCardElementQuery, DeleteCardElementReqBody};

let message: MessageId = "om_first".parse().unwrap();
let card: CardId = "card".parse().unwrap();
let element: ElementId = "status".parse().unwrap();
let body = DeleteCardElementReqBody { sequence: UpdateSequence::FIRST, uuid: None };
let _query = DeleteCardElementQuery::new(&message, &element, &body);
```

### Reading plain text

```rust
use larksuite_oapi_sdk_rs::id::{DocumentId, MessageId};
use larksuite_oapi_sdk_rs::service::docx::GetDocumentRawContentQuery;

let message: MessageId = "om_first".parse().unwrap();
let document: DocumentId = "doc".parse().unwrap();
let _query = GetDocumentRawContentQuery::new(&document);
```

```compile_fail,E0308
use larksuite_oapi_sdk_rs::id::{DocumentId, MessageId};
use larksuite_oapi_sdk_rs::service::docx::GetDocumentRawContentQuery;

let message: MessageId = "om_first".parse().unwrap();
let document: DocumentId = "doc".parse().unwrap();
let _query = GetDocumentRawContentQuery::new(&message);
```
