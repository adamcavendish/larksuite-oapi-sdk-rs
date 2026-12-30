# Agent conversations

Use `client.agent()` with an explicit user access token. The app must have
Agent enabled and the user must have access. These methods follow the
[Go Agent v1 resources](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b49832e017650d922c8f6f36313bbba2885c/service/agent/v1/resource.go)
and [conversation example](https://github.com/larksuite/oapi-sdk-go/tree/c0b5b49832e017650d922c8f6f36313bbba2885c/sample/agent),
including the [multipart filename fix](https://github.com/larksuite/oapi-sdk-go/commit/b6a41e150fd5ad80853ec13340564f4f21af3c2b).

The [Go conversation example](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b49832e017650d922c8f6f36313bbba2885c/sample/agent/README.md)
lists the following scopes for its workflow. For the additional
[history](#find-a-session-and-read-its-history) and
[session management](#rename-or-archive-a-session) methods, check the
permissions for each endpoint in the Open Platform console.

| Method | Scope | Result |
| --- | --- | --- |
| `file.create` | `doubao:file:write` | File URI for a message content block |
| `session.create` | `doubao:session:write` | Session ID and any accepted initial queries |
| `session_event.create` | `doubao:session.event:write` | User query or interrupted assistant snapshot |
| `session_event.stream` | `doubao:session.event:read` | One live server-sent event (SSE) stream |
| `session_message.get` | `doubao:session.message:read` | One message and its finalized items |

## Send a question and read the reply

Use a fresh UUID per logical write. Both creates send once. If you decide
to retry after an uncertain outcome, keep the original UUID and body.
Submission confirms acceptance. Generation can still fail.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use larksuite_oapi_sdk_rs::service::agent::{
    CreateSessionEventReqBody, CreateSessionReqBody, Event, StreamOptions,
};

# async fn chat(client: &LarkClient, user_token: String) -> Result<(), Box<dyn std::error::Error>> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let agent = client.agent();
let create = CreateSessionReqBody::new(uuid::Uuid::new_v4().to_string());
let session_id = agent.session.create(&create, &option).await?
    .data.and_then(|session| session.id).ok_or("missing session ID")?;

let question = CreateSessionEventReqBody::new(
    uuid::Uuid::new_v4().to_string(),
    vec![Event::text("How do server-sent events work?")],
);
let messages = agent.session_event.create(&session_id, &question, &option).await?
    .data.and_then(|data| data.messages).ok_or("missing messages")?;
let query_id = messages.first().and_then(|m| m.id.as_deref()).ok_or("missing query ID")?;

let mut options = StreamOptions::default();
let mut stream = agent.session_event.stream(&session_id, query_id, &options, &option).await?;
while let Some(frame) = stream.next_event().await? {
    if frame.event == "message.failed" {
        return Err("Agent generation failed".into());
    }
    let payload: serde_json::Value = serde_json::from_str(&frame.data)?;
    if payload["BaseResp"]["StatusCode"].as_i64().is_some_and(|code| code != 0) {
        return Err("Agent event rejected".into());
    }
    // Apply the event to your UI or storage before advancing the checkpoint.
    if payload["message"]["role"] == "assistant" {
        let assistant_id = payload["message"]["id"].as_str();
        // Keep this ID for interruption or a later status check.
    }
    options.last_event_id = stream.last_event_id().to_owned();
}
# Ok(())
# }
```

To submit the first turn during creation, use
`create.initial_events(vec![Event::text("Hello")])` and take the user query
from the creation response's `messages`. Omit the separate submission.
An empty initial batch creates an empty session.

## Upload a file and send it in a message

Provide nonempty bytes and a bare filename with an extension matching the
contents. PNG, JPG, JPEG, WebP and GIF files can be up to 20 MiB. Other files
can be up to 100 MiB. The SDK checks the effective extension for these limits.
The service determines the content type and permitted extensions.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use larksuite_oapi_sdk_rs::service::agent::{CreateFileReqBody, CreateSessionEventReqBody, Event};

# async fn attach(client: &LarkClient, option: &RequestOption, session_id: &str) -> Result<(), Box<dyn std::error::Error>> {
let agent = client.agent();
let upload = CreateFileReqBody::new(
    uuid::Uuid::new_v4().to_string(), "report.txt", b"April sales increased.".to_vec(),
).filename("April report.txt");
let uri = agent.file.create(upload, option).await?
    .data.and_then(|file| file.uri).ok_or("missing file URI")?;

let message = Event::Message {
    contents: vec![
        serde_json::json!({"type":"text","text":"Summarize this report."}).into(),
        serde_json::json!({"type":"file","uri":uri}).into(),
    ],
};
let batch = CreateSessionEventReqBody::new(uuid::Uuid::new_v4().to_string(), vec![message]);
agent.session_event.create(session_id, &batch, option).await?;
# Ok(())
# }
```

The optional `filename` form field overrides the name for the service while
preserving the original name on the binary part. Omit the setter to leave
out the field. Passing `""` sends an empty field. Use the returned URI unchanged
as a private file reference. Agent does not support downloading the file.

Uploads are sent once, including through `raw_request` and `raw_request_typed`.
If you retry an upload after an uncertain outcome, reconstruct the request with
the same UUID, names and bytes. Use a separate UUID for the message.

## Resume a stream

Save the full cursor **after** successful processing, scoped to the user,
session and query. Delete the checkpoint on an empty ID. A frame without an
ID inherits the stream cursor. The cursor may start with an assistant ID.
Keep the original **user query ID** in the URL.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::agent::{ReplyStream, StreamOptions};

async fn resume(client: &LarkClient, option: &RequestOption, session_id: &str,
                query_id: &str, checkpoint: String) -> Result<ReplyStream, LarkError> {
    let mut options = StreamOptions::default();
    options.last_event_id = checkpoint;
    client.agent().session_event.stream(session_id, query_id, &options, option).await
}
```

Set `Last-Event-ID` only through `StreamOptions` (up to 8192 bytes).
The SDK opens once without redirecting or reconnecting. `retry()` exposes
the server hint. The application handles replay and deduplication.
`text.delta` previews may be absent on replay. Replace previews with the
final `text` for the same item ID. Ordinary EOF ends this connection and
discards any incomplete frame. Check message status to confirm completion.

Defaults are 10 seconds to open, 60 seconds per idle read, 180 seconds
total from opening, and 1 MiB per event including comments. Limits must
be positive. The client's HTTP timeout can shorten the opening wait.
The total deadline includes application processing time and is checked
when reading. A failed read closes the stream. To cancel a pending read,
use `tokio::select!` and drop the stream on cancellation. Cancelling only
the read future leaves the stream available for another read.

## Interrupt generation and inspect the result

Dropping the stream or calling `close()` only stops reception. To stop
generation, submit `user.interrupt` with the **assistant message ID**.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::agent::{CreateSessionEventReqBody, Event, MessageStatus};

# async fn interrupt(client: &LarkClient, option: &RequestOption, session_id: &str, assistant_id: &str) -> Result<(), LarkError> {
let agent = client.agent();
let stop = CreateSessionEventReqBody::new(
    uuid::Uuid::new_v4().to_string(), vec![Event::interrupt(assistant_id)],
);
agent.session_event.create(session_id, &stop, option).await?;
let snapshot = agent.session_message.get(session_id, assistant_id, option).await?;
let status = snapshot.data.and_then(|d| d.message).and_then(|m| m.status);
if status == Some(MessageStatus::InProgress) {
    // Schedule a bounded follow-up read if a terminal result is needed.
}
# Ok(())
# }
```

A reply can finish before the interrupt takes effect. Terminal statuses
are `Completed`, `Failed` and `Cancelled`. Preserve unknown states for
inspection. Message reads use the client's ordinary retry policy without
automatic polling. Treat raw responses, message items and cursors as private.

## Find a session and read its history

Use `session.list` to find sessions the app created for the user. The first
page lists the most recently updated sessions. Use `session.get` to read
current metadata under `data.session`. Creation returns the ID directly
under `data.id`.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::agent::{HistoryOrder, HistoryQuery};

# async fn history(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let agent = client.agent();
let query = HistoryQuery::new().page_size(25);
let mut sessions = agent.session.list_by_iterator(query, option);
while let Some(session) = sessions.next().await? {
    let Some(id) = session.id else { continue };
    let snapshot = agent.session.get(&id, option).await?;
    let current = snapshot.data.and_then(|data| data.session);
    let oldest_first = query.order(HistoryOrder::Asc);
    let mut history = agent.session_message.list_by_iterator(&id, oldest_first, option).limit(50);
    while let Some(message) = history.next().await? {
        // Match each assistant reply to the user query using reply_id.
        let query_id = message.reply_id.as_deref();
#       let _ = query_id;
    }
#   let _ = current;
    break;
}
# Ok(())
# }
```

For one page, call `session.list(&query, option)` or
`session_message.list(id, &query, option)`. Both omit unset parameters. The
default page size is 20 and the maximum is 100. Sessions support descending
order only. Messages default to newest first by creation time. Queries and
replies count separately. In-progress replies contain only finalized items.

When `has_more` is true, pass the exact `page_token` to `query.page_token(token)`
with the same user, filters and order. Keep this cursor separate from the
SSE event ID. Iterators fetch on demand and stop on an empty page. A repeated
continuation fails before yielding a duplicate page. A positive `limit` caps
items across pages. The next page token skips any unread items buffered from
the current page, so checkpoint only after processing a whole page.

## Rename or archive a session

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn manage(client: &LarkClient, option: &RequestOption, id: &str, archive: bool) -> Result<(), LarkError> {
let sessions = client.agent().session;
if archive {
    sessions.delete(id, option).await?;
} else {
    let response = sessions.modify(id, "Trip notes", option).await?;
    let renamed = response.data.and_then(|data| data.session);
#   let _ = renamed;
}
# Ok(())
# }
```

Pass an empty string to `modify` to clear the name. `delete` archives the
session. It disappears from lists and dependent requests can return platform
code `404001`. Successful archival can omit `data`.

The SDK sends each rename or archive request at most once, including through
`raw_request` and `raw_request_typed`. It does not follow redirects for these
writes. After a timeout, check the current state before deciding to retry.
Ordinary reads retain the client's retry policy.
