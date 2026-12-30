# Agent conversations

Use `client.agent()` with an explicit user access token. The app must have
Agent enabled and the user must have access. These methods follow the
[Go v3.16.0 resources](https://github.com/larksuite/oapi-sdk-go/blob/v3.16.0/service/agent/v1/resource.go)
and [conversation example](https://github.com/larksuite/oapi-sdk-go/tree/v3.16.0/sample/agent).

| Method | Scope | Result |
| --- | --- | --- |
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
