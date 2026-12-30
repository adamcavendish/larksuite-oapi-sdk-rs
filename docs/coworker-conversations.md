# Coworker conversations

Use `client.coworker()` with a user or tenant access token. Check endpoint
permissions in the Open Platform console. These methods follow the Go SDK's
[Coworker resources](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b49832e017650d922c8f6f36313bbba2885c/service/coworker/v1/resource.go)
and [models](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b49832e017650d922c8f6f36313bbba2885c/service/coworker/v1/model.go).

## Start a conversation

Session creation returns an empty session. Sending a message returns the
user message and an assistant snapshot. Use the **assistant message ID** for
reply events and streaming. An accepted reply can still be pending.

Both writes are single-attempt. Supply a fresh, case-sensitive `client_token`
of at most 64 ASCII characters for each logical write. Reuse it only when
retrying that same request. Omitting the token can cause duplicate sessions
or messages on a manual retry.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use larksuite_oapi_sdk_rs::service::coworker::{
    CreateAgentEmployeeSessionReqBody, CreateSessionMessageReqBody, InputBlock,
    StreamOptions,
};

# async fn chat(client: &LarkClient, employee_id: &str, user_token: String) -> Result<(), Box<dyn std::error::Error>> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let coworker = client.coworker();
let create = CreateAgentEmployeeSessionReqBody::new()
    .client_token(uuid::Uuid::new_v4().to_string());
let session = coworker.agent_employee_session.create(employee_id, &create, &option).await?
    .data.and_then(|s| s.session_id).ok_or("missing session ID")?;

let question = CreateSessionMessageReqBody::new(vec![
    InputBlock::text("What changed in this week's project plan?"),
]).client_token(uuid::Uuid::new_v4().to_string());
let messages = coworker.session_message;
let reply = messages.create(&session, &question, &option).await?
    .data.and_then(|d| d.messages).ok_or("missing messages")?
    .into_iter().find(|m| m.role.as_deref() == Some("assistant"))
    .and_then(|m| m.message_id).ok_or("missing assistant message ID")?;

let mut options = StreamOptions::default();
let mut stream = messages.stream(&session, &reply, &options, &option).await?;
while let Some(frame) = stream.next_event().await? {
    // Process frame.event and frame.data before saving this checkpoint.
    options.last_event_id = stream.last_event_id().to_owned();
}
let snapshot = messages.get(&session, &reply, &option).await?
    .data.ok_or("missing snapshot")?;
if snapshot.status.as_deref() == Some("failed") {
    // snapshot.error holds the generation failure.
    return Err("Coworker generation failed".into());
}
# Ok(())
# }
```

## Read updates and history

- `session_message.get` returns a cumulative snapshot directly in `data`.
  Replace the old snapshot on refresh. Check the overall status even if a
  task block has finished.
- `session_message.events` reads one JSON batch. Process `data.events` in
  order. Append text deltas by block ID and replace task blocks. To switch
  to SSE on the same reply, set `StreamOptions.last_event_id` to the last
  processed `event_id`.
- `session_message.stream` opens one SSE connection. Reopen explicitly after
  disconnection with the saved cursor. EOF alone does not establish success.
  Check [stream and API errors](api-errors.md) separately from reply failures.
- Session and message lists return newest first. The server defaults to 20
  entries for omitted or nonpositive sizes and caps larger pages at 50.
  Keep opaque page tokens separate from stream checkpoints.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use larksuite_oapi_sdk_rs::service::coworker::PageQuery;

# async fn history(client: &LarkClient, employee_id: &str, option: &RequestOption) -> Result<(), Box<dyn std::error::Error>> {
let coworker = client.coworker();
let mut sessions = coworker.agent_employee_session.list_by_iterator(
    employee_id, PageQuery::new().page_size(10), Some(true), option,
);
while let Some(session) = sessions.next().await? {
    let id = session.session_id.ok_or("missing session ID")?;
    let mut history = coworker.session_message
        .list_by_iterator(&id, PageQuery::new(), option).limit(10);
    while let Some(_message) = history.next().await? {
        // Render the snapshot, including any unfinished assistant reply.
    }
}
# Ok(())
# }
```
