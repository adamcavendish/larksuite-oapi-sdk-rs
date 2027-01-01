# Events, WebSockets, and channels

Webhook handlers use `EventDispatcher` for typed event callbacks, signature
verification, and encrypted payload processing. The optional `ws` feature adds
long connections for event delivery; see
[`examples/ws_client.rs`](../examples/ws_client.rs).

Trusted user channels match the upstream Go SDK behavior. Configure the channel
before obtaining its control handle, start the client, then bind a user token
after the connection becomes ready. See
[`examples/ws_client.rs`](../examples/ws_client.rs) for the connection lifecycle
and [`examples/channel_send.rs`](../examples/channel_send.rs) for higher-level
messages.

```rust,no_run
use std::collections::HashMap;
use std::time::Duration;

# use larksuite_oapi_sdk_rs::{EventDispatcher, LarkClient};
# #[tokio::main]
# async fn main() -> Result<(), Box<dyn std::error::Error>> {
# let client = LarkClient::builder("APP_ID", "APP_SECRET").build()?;
# let dispatcher = EventDispatcher::new("VERIFICATION_TOKEN", "ENCRYPT_KEY");
let ws_client = client
    .ws_client(dispatcher)
    .channel_tag("trusted_channel")
    .websocket_query_params(HashMap::from([("env".into(), "staging".into())]));
let control = ws_client.control();
let task = tokio::spawn(ws_client.start());

while control.connection_id().is_none() {
    if task.is_finished() {
        task.await??;
        return Ok(());
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
}
control.attach_user("USER_ACCESS_TOKEN").await?;
// Later, before dropping the user session:
// control.detach_user("USER_ACCESS_TOKEN").await?;
control.close_and_wait().await;
task.await??;
# Ok(())
# }
```

`WsClientControl::close` requests shutdown without waiting, which is safe from
lifecycle callbacks. `close_and_wait` is for external teardown and waits until
the running client has stopped. The client honors a finite reconnect count from
the gateway bootstrap configuration, treats an inbound-silent connection as
failed after two ping intervals plus five seconds, and reconnects after either
that liveness timeout or a timed-out connection write. If the gateway URL is
invalid, the client keeps its current reconnect settings. The URL must use
`ws` or `wss` and include a host, with no user credentials or fragment.

The client bounds each connection write to ten seconds by default and accepts
`write_timeout` for a different bound. Event callbacks run independently of the
receive loop, so a slow callback does not mask a silent gateway. Use
`websocket_connector` when a custom proxy, TLS, or test dial transport is
needed; it affects only the WebSocket gateway dial, not the bootstrap HTTP
client.

For deployments that route the gateway through a dedicated host, configure
the host and handshake headers independently from the HTTP bootstrap request:

```rust,no_run
# use std::collections::HashMap;
# use larksuite_oapi_sdk_rs::{EventDispatcher, LarkClient, LarkError};
# fn configure(client: &LarkClient, dispatcher: EventDispatcher) -> Result<(), LarkError> {
let ws_client = client
    .ws_client(dispatcher)
    .connection_host("websocket.example.com:443")
    .connection_headers(HashMap::from([("X-Route".into(), "events".into())]));
# let _ = ws_client;
# Ok(())
# }
```

The host override preserves the server-provided scheme, path, and query. The
connection headers are copied to every handshake, including reconnects;
protocol-owned headers such as `Host`, `Upgrade`, and `Sec-WebSocket-*` are
rejected. These settings are for trusted application configuration and should
not be populated directly from end-user input.

### Fragmented WebSocket events

The client groups event fragments by `message_id` within one connection.
Each nonempty part must have the same count (`sum`) and a zero-based
index (`seq`) below that count. A repeated index replaces the previous
part. Once all parts arrive, the client joins them in index order and
dispatches one event. The ACK uses the frame that completed the message.

Each accepted part renews a five-second window. After five seconds of
inactivity, later fragments cannot reuse the expired parts. Empty parts,
missing IDs, invalid indices and conflicting counts do not extend this
window or trigger an ACK. Reconnecting clears all partial messages.

### WebSocket callbacks and shutdown

`on_ready` runs for each active connection. After a retry, including a
replacement following a clean gateway close, `on_reconnected` runs first.
Calling `close()` there skips the next `on_ready`. The SDK clears the device
ID before `on_disconnected`. Dropping the running `start()` future also
clears the ID, but does not run the disconnect callback.

With panic unwinding enabled, a panic in a lifecycle or error callback
does not change the connection result or retry policy. If a WebSocket
event or interactive callback panics, the SDK sends no ACK for that frame
and continues handling other messages. Returning an error still produces
a 500 ACK. SDK tracing omits panic values. The process panic hook still
runs and may print them, so keep secrets out of panic messages.
`panic=abort` terminates the process.

### Gateway handshake failures

`start()` checks the gateway host and handshake headers before retrieving
credentials or contacting the bootstrap endpoint. Invalid settings return
`LarkError::IllegalParam` even when automatic reconnects are disabled.

For rejected upgrades, match `error.event()` against
`Some(EventError::Handshake { status, code, auth_code, log_id })`. The
HTTP status, optional nonzero `Handshake-Status` and optional
`Handshake-Autherrcode` are separate. Only the reconnect decision falls
back to HTTP status when the handshake status is absent or invalid. With
automatic reconnects enabled, status `403` or status `514` with
`Handshake-Autherrcode: 1000040350` (connection limit) stops the client
after `on_error` and returns the error from `start()`. Other handshake
failures follow the configured retry policy. With `auto_reconnect(false)`,
runtime failures still reach `on_error` and the run returns `Ok(())`.

This policy applies to the WebSocket upgrade after endpoint discovery.
An HTTP 403 from tenant token endpoint discovery still follows the
[bootstrap retry policy](#connect-with-a-tenant-access-token).

## AppSecret and ClientAssertion endpoint discovery

The default WebSocket client requests a gateway from
`POST /callback/ws/endpoint`. Supply an AppSecret or configure a
[ClientAssertion provider](marketplace-client-assertion.md#websocket-connections).
Without either credential or a tenant token provider, `start()` returns
`LarkError::IllegalParam` for `app_secret` before making a request.

The SDK accepts a gateway and its reconnect settings only after an HTTP
200 response with code zero and a valid WebSocket URL. With automatic
reconnects enabled, an empty assertion or a permanent business rejection
ends the run after `on_error`. Codes `1` and `1000040343`, non-200 responses
and provider failures follow the configured retry policy. When reconnects
are disabled, runtime failures still reach `on_error` and the run returns
`Ok(())`.

## Connect with a tenant access token

Use an external token provider when the configured domain supports
`POST /callback/ws/v2/endpoint`. Set a nonblank AppID. The SDK checks it
before calling the provider. AppSecret can be empty and is ignored.
The HTTP body remains `{}`. The provider supplies a current tenant access
token before each endpoint request, including reconnects. It owns caching and
refresh. The token authenticates the HTTP endpoint request, and the returned
gateway URL is used for the WebSocket handshake.

```rust,no_run
use std::{future::Future, pin::Pin, sync::Arc};

use larksuite_oapi_sdk_rs::ws::TenantAccessTokenProvider;
use larksuite_oapi_sdk_rs::{EventDispatcher, LarkClient, LarkError};

struct EnvTokenProvider;

impl TenantAccessTokenProvider for EnvTokenProvider {
    fn retrieve_token(&self) -> Pin<Box<dyn Future<Output = Result<String, LarkError>> + Send + '_>> {
        Box::pin(async {
            std::env::var("LARK_TENANT_ACCESS_TOKEN")
                .map_err(|_| LarkError::Token(larksuite_oapi_sdk_rs::TokenError::Provider))
        })
    }
}

# async fn run(dispatcher: EventDispatcher) -> Result<(), LarkError> {
let client = LarkClient::builder("APP_ID", "").build()?;
client
    .ws_client(dispatcher)
    .tenant_access_token_provider(Arc::new(EnvTokenProvider))
    .start()
    .await?;
# Ok(())
# }
```

The environment variable illustrates the provider API. In a long-running
deployment, read the current token from the credential service used by your
application. The token value is the raw string without the `Bearer ` prefix.
ClientAssertion and trusted-user channel tags require the legacy bootstrap
mode.

The client cancels a pending token request before `close_and_wait` returns.
Provider error messages are redacted. The `on_error` callback can still
receive HTTP status codes, platform error codes and diagnostic IDs. Keep
credentials out of provider log IDs.

With automatic reconnects enabled, `start()` reports an empty or malformed
token to `on_error` and returns the error without reconnecting. The same
applies to a nonzero business code in an HTTP 200 response from the v2
endpoint, except for `1` (system busy) and `1000040343` (internal error).
Those two codes, non-200 responses and errors returned by the provider
follow the configured reconnect policy. With `auto_reconnect(false)`,
inspect `on_error` for runtime failures. The single attempt still returns
`Ok(())` after reporting them.

See the Go SDK [tenant token contract](https://github.com/larksuite/oapi-sdk-go/pull/256)
and [AppID requirement](https://github.com/larksuite/oapi-sdk-go/pull/258).

### Discover the gateway with a DPoP-bound tenant token

Use `tenant_dpop_binding_provider` when the platform issued the tenant token
with `token_type=DPoP`. Keep the token paired with its original key. For
example, a credential service can publish a new `DPoPBinding` on a Tokio
watch channel whenever it refreshes the token. Publish `None` to withdraw
the current binding.

```rust,no_run
use std::{future::Future, pin::Pin, sync::Arc};

use larksuite_oapi_sdk_rs::ws::TenantDPoPBindingProvider;
use larksuite_oapi_sdk_rs::{DPoPBinding, EventDispatcher, LarkClient, LarkError};
use tokio::sync::watch;

struct TenantBindings(watch::Receiver<Option<DPoPBinding>>);

impl TenantDPoPBindingProvider for TenantBindings {
    fn retrieve_binding(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<DPoPBinding, LarkError>> + Send + '_>> {
        Box::pin(async {
            self.0.borrow().clone().ok_or_else(|| {
                LarkError::Token(larksuite_oapi_sdk_rs::TokenError::Provider)
            })
        })
    }
}

async fn listen(
    dispatcher: EventDispatcher,
    bindings: watch::Receiver<Option<DPoPBinding>>,
) -> Result<(), LarkError> {
    LarkClient::builder("APP_ID", "").build()?
        .ws_client(dispatcher)
        .tenant_dpop_binding_provider(Arc::new(TenantBindings(bindings)))
        .start()
        .await
}
```

Each discovery attempt reads one binding and signs the resolved HTTP
destination with the client's DPoP clock. A reconnect gets a new proof even
when the binding is unchanged. Updating the binding leaves an established
connection open. Only the discovery POST carries `Authorization: DPoP …`
and the `DPoP` proof. The client never forwards them to the gateway handshake,
follows a signed redirect or falls back to AppSecret.

Select only one tenant provider. Keep the domain free of queries and
fragments. Leave `Authorization` and `DPoP` out of default, bootstrap and
handshake headers. The same AppID, ClientAssertion and channel tag rules
apply as for Bearer discovery. See [proof targets](dpop.md#proof-targets)
and [failure handling](api-errors.md#websocket-tenant-token-failures).

## HTTP webhook authentication and credential rotation

When `EventDispatcher` has a nonempty verification token and no encrypt key,
HTTP events must supply a matching token: top-level `token` for v1 and
`header.token` for v2, including v2 callbacks. A v2 payload cannot authenticate
with a top-level token. Missing, null, empty, non-string and mismatched tokens
are rejected before business handlers run. Both event and card URL challenges
must supply a matching top-level token when a verification token is configured.
This closes the previous token-only authentication gap; senders that omitted
the configured token now receive an error.

Encrypted ordinary events retain SHA256 signature checks. Legacy
`CardActionHandler` retains its SHA1 signature contract without requiring a body
token on ordinary card actions. `skip_sign_verify` skips signatures only; it
does not bypass configured HTTP token checks. Empty verification tokens retain
the existing compatibility behavior. Trusted WebSocket delivery uses a private
internal path without HTTP authentication or decryption.

Both handlers accept `with_webhook_credentials_provider` with an
`Arc<dyn WebhookCredentialsProvider>`. The provider synchronously returns one
owned `WebhookCredentials` snapshot, containing the complete encrypt key and
verification token pair, before each HTTP request is parsed or decrypted.
Registration does not call the provider. In-flight requests keep their snapshot;
later requests can observe a rotation. Without a provider, constructor credentials
are used. A successful empty pair retains the existing empty-credential behavior.
Failures reject requests without falling back to constructor credentials; the SDK
returns a fixed error without credential details. Provider panics are caught when
unwinding is enabled, but the process panic hook can still run and `panic=abort`
cannot be recovered. Do not include secrets in panic values.

Providers must be thread safe, fast, and read local cached configuration. Refresh
KMS or other external configuration outside the request path; the synchronous
API has no I/O timeout or cancellation mechanism. Trusted WebSocket delivery
never invokes the provider. `parse_req` and `decrypt_event` remain separate
static-credential utilities; use `handle` for request-scoped dynamic credentials.
See [`examples/event_handler.rs`](../examples/event_handler.rs) for a local
snapshot and complete-pair rotation example.

### HTTP webhook responses

If an event handler, interactive callback or legacy card action panics,
the HTTP adapters return status 500 with `{"msg":"Server Internal Error"}`.
The SDK omits the panic payload from the response and tracing. Recovery
requires unwinding and the process panic hook can still print the payload.
An application error becomes a sanitized HTTP 500 response. WebSocket
delivery has [separate ACK behavior](#websocket-callbacks-and-shutdown).

## Card action callbacks

Subscribe to `card.action.trigger` and register
`EventDispatcher::on_card_action_trigger` for HTTP or WebSocket. Registering
both the modern and legacy subscriptions can deliver the same click twice.
With the `channel` feature, `on_card_action`, `on_event` and a channel
responder share one `Arc<NormalizedCardAction>`. Call `action.as_request()`
to borrow the complete `CardActionTriggerRequest`.
An explicit dispatcher callback retains the reply. Alternatively, register
one `respond_to_card_action` handler on the channel. With observers alone
a successful callback acknowledges the click with `{}`. Observers and the
responder share the three-second deadline. A failing observer prevents a
successful reply.

If you named the low-level `CallbackHandlerFn` alias directly, its inputs
are now an optional event header and the owned event value. Its future
returns a fallible `EventResp`. The `on_callback` registration method
continues to accept a handler with one event argument.

The dispatcher maps `header.event_id` to `request.event_id` and
`header.tenant_key` to `request.app_tenant_key` for deduplication and
routing. These fields are absent when decoding
just the event object. The operator's tenant can differ. Check the actor's
`open_id`, `user_id` or `union_id` in the appropriate namespace, and verify
access to the target message and its current revision. A verified request
can still carry a stale or unauthorized action. Some hosts omit message
or chat IDs. Use `ReceivedId::require()` only where your operation needs
one. The user ID requires `contact:user.employee_id:readonly`.

`ChannelEvent` and `NormalizedCardAction` are in-process deliveries.
Version 0.5 removes their Serde implementations. Use the application's
0.4 schema for existing records. For a queue or database, write a versioned
record with the configured app ID, verified receiving tenant, event ID and
the authorized actor, target and action your job needs. Reject missing
routing information if your job requires it. Exclude update tokens and
raw form data.
Serializing `action.as_request()` explicitly produces the protocol body.
It can include the update token and omits `event_id` and `app_tenant_key`.

The [platform response window](https://open.feishu.cn/document/uAjLw4CM/ukzMukzMukzM/feishu-cards/handle-card-callbacks)
is **three seconds**. Run both modern and legacy HTTP card handlers on a
Tokio runtime with the time driver enabled. HTTP requires status 200 and
forbids redirects. For
a successful WebSocket callback the ACK carries the same JSON encoded in
Base64. Ordinary events have no callback data. The SDK starts a local
three-second deadline at dispatch, including authentication and decoding.
It drops a pending card handler on timeout and reports failure without
callback data. This cooperative limit cannot interrupt blocking code, undo
work already started, or account for network transit. Reserve time for
the reply. Ordinary events and URL previews have separate lifecycles.

The [offline example](../examples/card_action_handler.rs) authorizes a
button click, checks its revision and commits work to an outbox before
acknowledging it. It distinguishes a duplicate, a deliberate no-op, an
application refusal and an unconfirmed enqueue. Keep long jobs outside
the response path. A failure does not guarantee redelivery.

Use the optional `CardActionToken` only for the delayed message-card
update API. Wait until the acknowledgement succeeds before updating.
The token permits at most two updates within 30 minutes. The sent card
itself remains interactive for 30 days and updatable for 14 days, so a
later click can arrive after updates have expired. Store credentials
separately from logs, message IDs and delivery records.

### Legacy HTTP card actions

Use `CardActionHandler::new` for signed `card.action.trigger_v1` payloads.
It returns a flat `LegacyCardActionResponse` with an optional toast and
either a validated 1.0 document or a published template. Use
`CardAction::into_trigger()` to move the actor, context and control into
the modern request model. The legacy top-level timezone is available as
`legacy_timezone`. The original HTTP request remains transport-specific.

```rust
use larksuite_oapi_sdk_rs::{CardActionHandler, LegacyCardActionResponse, Toast};

let handler = CardActionHandler::new("VERIFICATION_TOKEN", "", |request| async move {
    let reply = LegacyCardActionResponse::acknowledge();
    if let Some(action) = request.action && action.tag()? == Some("button") {
        return Ok(reply.toast(Toast::new("Click received")?));
    }
    Ok(reply)
});
```

For the old JSON-returning constructor, migrate to `new_json`. It encodes a
JSON value, including a JSON string. `new_raw` sends trusted `Some(text)`
verbatim as JSON with status 200, and `None` produces `{"msg":"success"}`.
`new_custom` allows a custom status. All constructors use the same legacy
signature, credential rotation and URL challenge checks.

## Subscribe to incoming mail

Enable `mail.user_mailbox.event.message_received_v1` in the developer
console. Register `on_p2_mail_user_mailbox_event_message_received_v1` on
your webhook or WebSocket dispatcher to handle deliveries. The handler
receives the mailbox address and message ID when available.

To activate delivery for a mailbox, use a user access token with
`mail:event`. Pass `me` for the user's primary mailbox or a mailbox address.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
# async fn start(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let events = client.mail().user_mailbox_event;
events.subscribe("me", option).await?;
# Ok(())
# }
```

Both `subscribe` and `unsubscribe` send `{"event_type":1}` once without
retries or redirects. After a timeout, call `events.subscription("me", option)`
and check whether the returned `data.event_types` contains `1` before
retrying. Stopping the dispatcher leaves the subscription in place.
Call `events.unsubscribe("me", option)` when the last consumer stops.

## Subscribe to Minutes and video conference events

Enable each event in the developer console and grant the corresponding
scope. Register the handler on your webhook or WebSocket dispatcher before
subscribing. The REST call selects an event type for the current user across
resources. It needs a user access token even if the app already receives
other events over a tenant connection.

| Resource | Console event keys | User scope |
| --- | --- | --- |
| `client.minutes().minutes` | `minutes.minute.generated_v1` | `minutes:minutes.basic:read` |
| `client.vc().meeting` | `vc.meeting.participant_meeting_started_v1`, `vc.meeting.participant_meeting_joined_v1`, `vc.meeting.participant_meeting_ended_v1` | `vc:meeting.meetingevent:read` |
| `client.vc().note()` | `vc.note.generated_v1` | `vc:note:read` |
| `client.vc().recording()` | `vc.recording.recording_started_v1`, `vc.recording.recording_transcript_generated_v1`, `vc.recording.recording_ended_v1` | `vc:recording:read` |

For example, pass a generated Minutes token to your application for an
[explicit read](drive-files.md#searching-minutes). The event handler makes
no follow-up API requests.

```rust,no_run
use larksuite_oapi_sdk_rs::{EventDispatcher, LarkClient, LarkError, RequestOption};

fn register(dispatcher: EventDispatcher, queue: tokio::sync::mpsc::Sender<String>) -> EventDispatcher {
    dispatcher.on_p2_minutes_minute_generated_v1(move |event| {
        let queue = queue.clone();
        async move {
            if let Some(token) = event.minute_token {
                queue.send(token).await.map_err(|_| LarkError::Event(larksuite_oapi_sdk_rs::EventError::Handler))?;
            }
            Ok(())
        }
    })
}

async fn subscribe(client: &LarkClient, user_token: &str) -> Result<(), LarkError> {
    let option = RequestOption {
        user_access_token: Some(user_token.into()),
        ..Default::default()
    };
    client.minutes().minutes.subscribe_generated(&option).await?;
    Ok(())
}
```

For meeting notes use `client.vc().note().subscribe_generated(&option)`.
The `on_p2_vc_note_generated_v1` handler receives the note ID and subscriber
IDs in its payload's `event` field. Both generation subscriptions have a
matching `unsubscribe_generated` method.

Choose each participant or device event independently. The device events
cover a `recording_bean` connected to Feishu software. They use a separate
event family from `vc.meeting.recording_*`. Correlate transcript batches
by `session.unique_key`. Sentence times are milliseconds. Keep transcript
text, speaker identities and tokens out of logs.

```rust,no_run
use larksuite_oapi_sdk_rs::service::vc::{ParticipantMeetingEvent, RecordingEvent};
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
# async fn start(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
client.vc().meeting.subscribe(ParticipantMeetingEvent::Joined, option).await?;
client.vc().recording().subscribe(RecordingEvent::TranscriptGenerated, option).await?;
# Ok(())
# }
# async fn stop(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
// After the last consumer for each user and event type has stopped.
client.vc().meeting.unsubscribe(ParticipantMeetingEvent::Joined, option).await?;
client.vc().recording().unsubscribe(RecordingEvent::TranscriptGenerated, option).await?;
# Ok(())
# }
```

Every change is a separate POST sent once without retries or redirects.
Keep track of successful subscriptions if a later call fails. Disconnecting
or dropping a dispatcher leaves subscriptions in place. Only unsubscribe
when no other consumer needs that user's event.

## Creating and reading calendar events

**The existing `event.create` method now sends one request.** A timeout can
occur after the server has saved the event. Check the calendar before
resubmitting an unkeyed request. Creation requires a user or tenant token
with a scope such as `calendar:calendar.event:create` and a writable calendar.
Use JSON mode and pass credentials through the SDK's token options.

For retries, generate a unique key (for example a UUID) and save it with
the intended event before the first submission. The key is scoped to the app
and calendar. Reuse it with the same calendar, identity and body when resuming
that operation. Generate a fresh key for a different event.

```rust,no_run
use larksuite_oapi_sdk_rs::service::calendar::{CreateEventQuery, CreateEventReqBody};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn submit(client: &LarkClient, calendar_id: &str, saved_key: &str, body: &CreateEventReqBody, option: &RequestOption) -> Result<(), LarkError> {
let query = CreateEventQuery::new(calendar_id, body)
    .user_id_type("open_id")
    .idempotency_key(saved_key);
let created = client.calendar().event.create_by_query(&query, option).await?;
# Ok(())
# }
```

Omitting the key also selects a single attempt. An explicitly blank key is
rejected locally. With a key, the SDK reuses the original query and body for
eligible retries within `max_attempts`, including replacement of a rejected
managed token. Neither creation method follows redirects because a new URL
could drop the key. These guarantees apply to the typed creation methods.

### Writing descriptions, attachments and check-in settings

Pass `EventWriteOptions` to `CreateEventQuery::options` or
`PatchEventQuery::options`. Leave the request body's plain `description`
unset when supplying Markdown in `description_rich`. Even an empty string
counts as supplied. Use uploaded URLs for inline images. The SDK passes
Markdown through without reading local files.

Upload attachments first with `client.drive().media.upload_all`, using
`calendar` as the parent type and the calendar ID as the parent node.
The platform enforces a 25 MB total attachment limit. Use
`EventAttachmentChange::remove(file_token)` only on updates.

```rust,no_run
use larksuite_oapi_sdk_rs::service::calendar::{
    CheckInTime, EventAttachmentChange, EventCheckIn, EventWriteOptions,
    PatchEventQuery, PatchEventReqBody,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn update(client: &LarkClient, calendar_id: &str, event_id: &str, file_token: &str, option: &RequestOption) -> Result<(), LarkError> {
let files = [EventAttachmentChange::add(file_token)];
let mut check_in = EventCheckIn::new(true);
check_in.check_in_start_time = Some(CheckInTime::new("before_event_start", 15));
check_in.check_in_end_time = Some(CheckInTime::new("after_event_start", 5));
check_in.need_notify_attendees = Some(false);

let fields = EventWriteOptions::new()
    .description_rich("**Agenda**\n- Review the attached proposal")
    .attachments(&files)
    .event_check_in(&check_in)
    .source("schedule");
let body = PatchEventReqBody {
    need_notification: Some(false),
    ..Default::default()
};
let query = PatchEventQuery::new(calendar_id, event_id, &body).options(fields);
let updated = client.calendar().event.patch_by_query(&query, option).await?;
# Ok(())
# }
```

Use `EventCheckIn::new(false)` to disable check-in. Offsets are in minutes.
The SDK rejects invalid offsets and windows it can rule out without knowing
the event duration. Calendar checks the remaining timing constraints.
Check-in notifications are independent of event update notifications.

Both `event.patch` and `event.patch_by_query` now send once without redirects
or retries. Use a user or tenant token with a scope such as
`calendar:calendar.event:update` through the SDK's token options. Custom
Authorization headers and download mode are rejected. If an update times out,
read the event before resubmitting to avoid sending duplicate notifications.

### Event details and meeting notes

With `calendar:calendar.event:read`, request attendees and VC settings
explicitly. Both flags default to false. The attendee limit defaults to 10
and can be raised to 100. Meeting settings require a VC event and edit access.
When using a tenant token, `GetEventQuery` and `ListEventQuery` also accept
`op_user_id` to read a specific user's data.

`CalendarEvent.is_external` describes the event itself. Each attendee has
a separate `is_external` flag. Event details, recurring instances and search
metadata expose `is_webinar` when Calendar returns it. A webinar user or chat
may have a `webinar_role` such as `speaker` or `audience`. Rooms have no role.
The SDK omits this read-only field when serializing an attendee.

```rust,no_run
use larksuite_oapi_sdk_rs::service::calendar::GetEventQuery;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn inspect(client: &LarkClient, calendar_id: &str, event_id: &str, instance_id: &str, user_options: &RequestOption) -> Result<(), LarkError> {
let events = client.calendar().event;
let query = GetEventQuery::new(calendar_id, event_id)
    .need_meeting_settings(true)
    .need_attendee(true)
    .max_attendee_num(25);
let details = events.get_by_query(&query, user_options).await?;
let relations = events.get_instance_relation(calendar_id, instance_id, user_options).await?;
if let Some(data) = relations.data {
    let failures = data.failed_instance_ids;
    let meetings = data.instance_relation_infos;
}
# Ok(())
# }
```

For a recurring event, pass the specific occurrence's instance ID.
`get_instance_relation` requires a user token and reads one instance per
call. Check `failed_instance_ids` even after a successful request. The SDK
retains meeting IDs, note tokens and any meeting detail links in
`meeting_urls`, in response order. It requests regular notes and preserves
any AI notes the server includes. A missing entry leaves the outcome unknown.
Keep meeting links, settings, document tokens and raw responses out of logs.

### Reading calendar occurrences

Use `instance_view_range` for an agenda across the calendar or
`instances_iterator_by_query` to follow pages for one recurring series.
Both accept user or tenant credentials through SDK token options in JSON
mode, with a scope such as `calendar:calendar.event:read`. Both expose
`Instance::description_rich` alongside the plain description and
`Instance::self_rsvp_status` for the current calendar.

```rust,no_run
use larksuite_oapi_sdk_rs::service::calendar::InstancesEventQuery;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn read(client: &LarkClient, calendar_id: &str, series_id: &str, option: &RequestOption) -> Result<(), LarkError> {
let events = client.calendar().event;
let agenda = events
    .instance_view_range(calendar_id, 1_767_225_600, 1_772_323_199, Some("open_id"), option)
    .await?;

let query = InstancesEventQuery::new(calendar_id, series_id)
    .start_time("1767225600")
    .end_time("1772323199")
    .page_size(50);
let mut series = events.instances_iterator_by_query(&query).limit(100);
while let Some(occurrence) = series.next(option).await? {
    if occurrence.is_exception == Some(true) {
        // A changed or cancelled occurrence can differ from its series.
        let status = occurrence.status.as_deref();
    }
}
# Ok(())
# }
```

The agenda helper accepts inclusive Unix seconds. It reads earlier windows
first, keeping each interval shorter than 40 days. Calendar errors
`193103` (range too long) and `193104` (too many events) can trigger
smaller requests. Splitting stops after ten levels, or for `193104` when
the span is already two hours or less. An unrecoverable error discards
partial results. Use `instance_view_by_query` for a single window without
automatic splitting.

The helper keeps the first occurrence with a given event ID, start and end.
It distinguishes all-day dates and time zones, preserves rows missing a
key field and includes cancellations. Results follow window and response
order. The SDK never infers the current user's RSVP from the room list.

For a recurring series, supply the master event ID and a window of at most
two years. Use `InstancesEventQuery::page_token` to resume. The iterator
fetches lazily with the same filters and stops on an empty page, the last
page or the item limit. Use the same credentials for every call to `next`.
A page token resumes at a page boundary and can skip buffered items if the
limit falls inside a page. For exact page boundaries and response metadata,
use `instances_by_query` directly.

### Deleting events and replying to invitations

Use `event.delete` or `event.delete_by_query` for normal deletion. Calendar
notifies attendees by default. Cancelling a single occurrence keeps a
placeholder so Calendar can exclude it when expanding the series.
Both methods return the platform error if the event was already deleted.

When the desired outcome is that the event is absent, use
`delete_if_exists`. It sends one DELETE and maps only Calendar code
`193003` to `DeleteEventOutcome::AlreadyDeleted`, retaining the diagnostic
ID when available. Other errors, including unrelated HTTP 404 responses,
still propagate.

```rust,no_run
use larksuite_oapi_sdk_rs::service::calendar::{DeleteEventOutcome, DeleteEventQuery};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn cancel(client: &LarkClient, calendar_id: &str, event_id: &str, option: &RequestOption) -> Result<bool, LarkError> {
let query = DeleteEventQuery::new(calendar_id, event_id).need_notification(false);
let outcome = client.calendar().event.delete_if_exists(&query, option).await?;
Ok(matches!(outcome, DeleteEventOutcome::AlreadyDeleted(_)))
# }
```

**Clearing an exception can make the original occurrence visible again.**
Use `DeleteEventQuery::for_exception_cleanup(calendar_id, &instance)?`
only for a selected exception during a series-wide change. Pass the
instance returned by the series read for this calendar. The SDK checks
`is_exception` and the event ID locally, without fetching the series or
verifying the instance against the server. It sends `delete_exception=true`
and `need_notification=false` for that one record, including a cancelled
placeholder. It never scans for other exceptions or deletes the master
as a follow-up.

To respond to an invitation, choose `RsvpStatus::Accept`,
`RsvpStatus::Decline` or `RsvpStatus::Tentative`.

```rust,no_run
use larksuite_oapi_sdk_rs::service::calendar::{ReplyEventReqBody, RsvpStatus};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn respond(client: &LarkClient, calendar_id: &str, event_id: &str, option: &RequestOption) -> Result<(), LarkError> {
let reply = ReplyEventReqBody::new(RsvpStatus::Tentative);
client.calendar().event.reply(calendar_id, event_id, &reply, option).await?;
# Ok(())
# }
```

Use a user or tenant token with `calendar:calendar.event:delete` for
deletion or `calendar:calendar.event:reply` for replies. Both operations
now validate IDs and SDK token options before sending. Custom Authorization
headers and download mode are rejected. The existing string-based reply
body accepts only `accept`, `decline` and `tentative`. Typed calls send once
without redirects or retries. Check the event state after a timeout before
deciding whether to resubmit.

### Managing event attendees

Use `client.calendar().attendee` for invitations, removals and one-page
reads. With a user or tenant token, use a scope such as
`calendar:calendar.event:update` for changes and
`calendar:calendar.event:read` for lists.

```rust,no_run
use larksuite_oapi_sdk_rs::service::calendar::{
    AttendeeIdentity, CreateAttendeeQuery, CreateAttendeeReqBody, EventAttendee,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn invite(client: &LarkClient, calendar_id: &str, event_id: &str, room_id: &str, contact: &str, guest_id: &str, option: &RequestOption) -> Result<(), LarkError> {
let mut room = EventAttendee::new(AttendeeIdentity::Resource { room_id });
room.operate_id = Some(contact.to_owned());
let body = CreateAttendeeReqBody {
    attendees: Some(vec![room, EventAttendee::new(AttendeeIdentity::User { user_id: guest_id })]),
    need_notification: Some(false),
    ..Default::default()
};
let query = CreateAttendeeQuery::new(calendar_id, event_id, &body)
    .user_id_type("open_id")
    .add_operator_to_attendee(false);
let result = client.calendar().attendee.create_by_query(&query, option).await?;
if let Some(data) = result.data {
    let attendee_ids: Vec<_> = data.items.into_iter()
        .filter_map(|attendee| attendee.attendee_id)
        .collect();
    if let Some(filtered) = data.filtered_users {
        for user in filtered {
            let id = user.user_id;
            let reason = user.filter_type;
            // Report the skipped invitation to the organizer.
        }
    }
}
# Ok(())
# }
```

A successful request can leave some or all users out of the event.
Check `filtered_users` even when `success()` is true. Each entry can include
a user ID in the requested `user_id_type` and a reason such as
`collaboration_permission`. An omitted list gives no information about
filtering. Avoid resending the entire batch to resolve a permission issue.

An invitation accepts up to 1,000 attendees, including at most 100 rooms.
Use one identity per invitee. On app-created events, supply the room
contact as `operate_id`. Calendar invites that contact by default.
`add_operator_to_attendee(false)` keeps the contact off the invitee list.
The legacy `add_operator_edit_call_permission` field retains its original
wire name. Both creation (`data.attendees`) and listing (`data.items`)
expose the returned attendees in Rust's `data.items`.

Remove invitees using their event-specific `attendee_ids`, their identities
in `delete_ids`, or both. The combined limit is 500 per request. The SDK
does not look up IDs or split the request.

```rust,no_run
use larksuite_oapi_sdk_rs::service::calendar::{
    AttendeeIdentity, DeleteAttendeeQuery, DeleteAttendeeReqBody,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn remove(client: &LarkClient, calendar_id: &str, event_id: &str, chat_id: &str, option: &RequestOption) -> Result<(), LarkError> {
let identities = [AttendeeIdentity::Chat { chat_id }];
let body = DeleteAttendeeReqBody {
    need_notification: Some(false),
    ..Default::default()
};
let query = DeleteAttendeeQuery::new(calendar_id, event_id, &body)
    .delete_ids(&identities);
client.calendar().attendee.delete_by_query(&query, option).await?;
# Ok(())
# }
```

Invitations and removals notify attendees by default. Both positional and
query methods now send once without retries or redirects. Use SDK token
options. Custom Authorization headers and download mode are rejected on
writes. After a timeout, check the current attendees before resubmitting.

Use `ListAttendeeQuery::need_resource_customization(true)` to request room
form data with event edit access. Calendar treats page sizes under 10 as
10 and supports up to 100. Resume with the unchanged `page_token` while
`has_more` is true. For chat invitees, use the returned `attendee_id` with
`client.calendar().attendee_chat_member.list_by_query` to read individual
RSVPs. Both `ListAttendeeQuery` and `ListChatMemberQuery` accept
`op_user_id` with a tenant token to read on behalf of a user.

## Finding and sharing events

Use `client.calendar().event.search_event(&query, &option)` to find event
cards by keyword, calendar, attendees, rooms or time range. Build the query
with [`CalendarEventSearchQuery`](../src/service/calendar/v4/event_search.rs).
Results retain the highlighted `display_info` and the event IDs in
`meta_data`. Pass `next_page_token()` back with the same filters to continue.
The existing `event.search` method still returns full event objects.

Use `event.share_info(calendar_id, event_id, &option)` to retrieve a share
link. Both calls accept user or tenant credentials with a scope such as
`calendar:calendar.event:read`. Treat the returned link as private. The SDK
leaves it up to the caller to share the link or join the event.

## Scheduling meetings and checking rooms

For each busy interval, `client.calendar().freebusy.batch` can return the
source event's `event_id` and `summary`. Only `is_timeoff == Some(true)`
identifies time off. `Some(false)` means an ordinary event. `None` means
the source is unknown or the caller lacks access to that information.

Use `client.calendar().freebusy` to suggest times and find rooms with a user
or tenant token and `calendar:calendar.free_busy:read`. Pass RFC 3339 times
with explicit offsets. Include yourself in the attendee IDs if your own
availability matters. Each room search covers one time slot.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::calendar::{FindRoomsRequest, SuggestTimesRequest};

# async fn example(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let freebusy = client.calendar().freebusy;
let attendees = ["ou_alice", "ou_bob"];
let window = SuggestTimesRequest::new("2026-12-21T09:00:00+08:00", "2026-12-21T17:00:00+08:00")
    .duration_minutes(60)
    .timezone("Asia/Shanghai")
    .attendee_user_ids(&attendees);
let response = freebusy.suggest_times(&window, option).await?;
let suggestions = response.data.and_then(|data| data.suggestions).unwrap_or_default();
for slot in suggestions {
    let (Some(start), Some(end)) = (slot.event_start_time, slot.event_end_time) else {
        continue;
    };
    let query = FindRoomsRequest::new(&start, &end)
        .city("Shanghai")
        .min_capacity(2)
        .attendee_user_ids(&attendees);
    let result = freebusy.find_rooms(&query, option).await?;
    if let Some(rooms) = result.data.and_then(|data| data.available_rooms)
        && !rooms.is_empty()
    {
        println!("{} candidates for {start}", rooms.len());
        break;
    }
}
# Ok(())
# }
```

For an existing event, call `freebusy.check_room_availability` with a
`CheckRoomAvailabilityRequest` containing the calendar ID, event ID,
proposed times and room IDs. The minimum scope for this standalone check
has not been verified. Inspect each room's `status` in `room_availabilities`.
Only `available` confirms availability at the time of the check.
`need_approval` can include an approval mode and a duration threshold in
seconds. Missing results, unknown states and errors leave availability
unconfirmed. These calls never book rooms, submit approvals or edit events.

## Calendar share-token joins

Calendar invitations provide an opaque share token through their link, QR
code, or RSVP card. Join with that token; the endpoint deliberately has no
event-ID alternative.

```rust,no_run
use larksuite_oapi_sdk_rs::service::calendar::v4::JoinCalendarEventReqBody;
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

# async fn example() -> Result<(), larksuite_oapi_sdk_rs::LarkError> {
let client = LarkClient::builder("APP_ID", "APP_SECRET").build()?;
client
    .calendar()
    .calendar
    .join_event(
        &JoinCalendarEventReqBody::new("CALENDAR_SHARE_TOKEN"),
        &RequestOption::default(),
    )
    .await?;
# Ok(())
# }
```

## IM message receive events

Default features include HTTP dispatch, receiving and decoding message
content, sending single messages and transferring attachments by key.
Enable `axum` for HTTP adapters or `ws` for long connections.
Enable `messaging` for [long messages](long-messages.md), coalesced edits,
and uploads from a file or URL. Combining `ws` and `messaging` leaves
runtime policy disabled. The `channel` feature adds that policy and
enables both of these features.

The typed `im.message.receive_v1` handler receives a `P2MessageReceiveV1`.
Use `event.message.identifiers()?` to check the selected message, then pass
`ids.message_id()` directly to the IM reply API. See the
[identifier guide](identifiers.md) for handling partial sender identities
and malformed message relationships.
Read `sender.is_agent` and each `message.mentions[i].is_agent` to identify
agent employees. `None` means the platform omitted the flag. Only
`Some(false)` is an explicit negative.

When a topic reply is also sent to the chat, `message.sync_to_chat_info`
can link the two messages. Its optional fields are `thread_id` for the root
thread, `related_message_id` for the counterpart and `type_` for the numeric
platform type. The SDK preserves unknown type values.

Decode on demand with the same options used for
[REST history](im-chat-and-feed-groups.md#reading-received-messages).
The following function counts visible mention references in an event.
An unknown message type remains available to the caller. A damaged known
body returns a local error without embedding the author's text.

```rust
use larksuite_oapi_sdk_rs::events::im::P2MessageReceiveV1;
use larksuite_oapi_sdk_rs::service::im::{ContentKind, DecodeOptions};
use larksuite_oapi_sdk_rs::LarkError;

fn mention_count(event: &P2MessageReceiveV1) -> Result<Option<usize>, LarkError> {
    let options = DecodeOptions::default().locale("zh_cn");
    let message = event.message.decode_with(&options)?;
    let content = message.content();
    if matches!(content.kind(), ContentKind::Unknown) {
        return Ok(None);
    }
    Ok(Some(content.mentions().count()))
}
```

## Inbound message delivery

Use `EventDispatcher` directly for a typed subscription. Enable `channel`
only when the application needs admission, tenant-scoped bot identity,
deduplication or observers. Add `ws` alone to run the dispatcher on a long
connection. A channel owns the client handle and its dispatcher. Build it
before starting either transport.

```rust,no_run
# #[cfg(feature = "channel")]
# async fn run(client: &larksuite_oapi_sdk_rs::LarkClient, dispatcher: larksuite_oapi_sdk_rs::EventDispatcher) -> Result<(), Box<dyn std::error::Error>> {
use larksuite_oapi_sdk_rs::channel::{BotIdentity, Channel};
use larksuite_oapi_sdk_rs::event::{CardActionTriggerResponse, Toast};
use larksuite_oapi_sdk_rs::service::im::DecodeOptions;

let channel = Channel::builder(client, dispatcher)
    .bot_identity("receiving-tenant", BotIdentity {
        open_id: Some("ou_bot".parse()?),
        ..Default::default()
    })
    .on_message(|message| async move {
        let body = message.decode_content(&DecodeOptions::default())?;
        let _attachments = body.attachments().count();
        // Await durable enqueue here if successful delivery requires it.
        Ok(())
    })
    .respond_to_card_action(|action| async move {
        // Authorize the operator and validate the action before accepting it.
        let request = action.as_request();
        let _operator = request.operator.as_ref();
        Ok(CardActionTriggerResponse::acknowledge().toast(Toast::new("Received")?))
    })
    .build()?;
let http_dispatcher = channel.dispatcher();
let control = channel.control();
// Pass http_dispatcher to the HTTP adapter when using webhooks.
// Here the application limits the connection to one minute.
let mut running = tokio::spawn(channel.start());
tokio::select! {
    result = &mut running => result??,
    _ = tokio::time::sleep(std::time::Duration::from_secs(60)) => {
        control.close_and_wait().await;
        running.await??;
    }
}
# Ok(())
# }
```

`build()?` returns `IllegalParam` with `ParameterKind::Conflict` when two
responders claim the same card action or a channel handler would shadow an
ordinary dispatcher route. The channel registers only the routes used by
its handlers. A general `on_event` observer subscribes to all supported
routes. Message, reaction, membership, rejection and card observers share
the delivered object through `Arc`. A typed handler runs before the general
observers. A conflicting header `app_id` stops a channel card action
before any observer or responder, including an existing dispatcher
responder. Older deliveries that omit the app ID still work. A standalone
dispatcher does not apply channel app checks.

`dispatcher()` shares the same delivery state with HTTP and retains
normal signature, token and decryption checks. Only the authenticated WS
transport can bypass HTTP preprocessing.

### Identity and admission

The channel uses the client app ID and the receiving tenant key from the
event **header**. The sender's tenant may be different in external chats.
An absent or invalid tenant or a conflicting app ID fails automatic message
delivery before a lookup. Read `message.context` to distinguish the receiving
app, tenant and event from the sender. Bare `NormalizedMessage::from_event`
has no envelope and leaves the context empty.

Supply `bot_identity(tenant, identity)` in the builder or
`remember_bot_identity(tenant, identity)?` after construction to pin a
trusted identity without a lookup. Give at least one person ID and, when
known, the matching app ID. Otherwise the channel uses a tenant token for
`GET /open-apis/bot/v3/info`. Call `get_bot_identity` with a
`RequestOption::tenant_key` to warm one receiving tenant or inspect a
lookup failure. Supply only credentials for that tenant.

Concurrent refreshes for one tenant share the same lookup. Other tenants
can refresh independently. `BotIdentityCacheConfig` defaults to 256 entries,
30 minutes of freshness, a one-minute cooldown after failure and no stale
fallback. The minimum cooldown is 30 seconds. A nonzero `max_stale` permits
bounded reuse after expiry only after a failed refresh. Pins and in-flight
lookups are never evicted. If they fill the cache, a new tenant receives
`EventError::BotIdentityCapacity`. When adding fields to an existing cache
configuration, use `..Default::default()` for the new limits.

The bot's own messages are always rejected. Other apps and bots require
`allow_bot_senders(true)`. Explicit agent employees require
`allow_agent_senders(true)`. An actor marked as both needs both permissions.
A missing or unfamiliar `sender_type` returns `UnknownSenderType`.
With the default 30-minute age limit, `message.create_time` must contain
Unix milliseconds. A missing or malformed timestamp returns
`InvalidCreateTime`. An older message returns `Stale`. Set
`max_event_age(None)` to disable this check.

Group allowlists use `ChatId`. Supply a receiving tenant and a `PersonId`
to `allow_sender` and `allow_dm_sender`. An enabled list denies anyone
missing from that tenant's entries. A local `UserId` must also come
from the receiving tenant. To admit an external participant, list their
open ID or union ID for the receiving tenant. ID kinds remain distinct
even when their strings match.

```rust
# #[cfg(feature = "channel")]
# fn example() -> Result<(), Box<dyn std::error::Error>> {
use larksuite_oapi_sdk_rs::channel::{ChannelPolicy, DmMode};
use larksuite_oapi_sdk_rs::id::PersonId;

let local = PersonId::UserId("user_1".parse()?);
let policy = ChannelPolicy::default()
    .allow_sender("north", local.clone())
    .dm_mode(DmMode::Allowlist)
    .allow_dm_sender("north", local);
// A local "user_1" in another tenant has no entry in either list.
# Ok(())
# }
# #[cfg(feature = "channel")]
# example().unwrap();
```

Only `p2p` uses DM policy. A missing or unrecognized chat type returns
`RejectReason::UnknownChatType`. Group admission requires a bot mention
by default. The channel matches one unambiguous structured identity to
its visible `@_user_N` placeholder. A post can instead include a visible
`<at>` tag with the same open ID as the structured mention. A structured
mention of everyone also needs a visible `@_all` placeholder or a rich
text mention of `all` and requires `respond_to_mention_all(true)`.
A display name, prose containing `@all`, an escaped marker or code cannot
establish a mention. A damaged body cannot establish one either. Disabling
`require_mention` allows a caller to implement follow-up rules.

`NormalizedMessage::from_event(event)?` checks message relationships and
retains the original encoded body. Replace the old `text` and `resources`
fields with `let body = message.decode_content(&DecodeOptions::default())?;`
and use `body.text()` and `body.attachments()`. Resource placeholders require
`RenderStyle::WithPlaceholders`. Meeting and calendar times are Unix
milliseconds, so the application chooses a display timezone. A malformed ID
stops automatic delivery before the bot lookup. Manual admission reports
`RejectReason::InvalidIdentifier`.

### Shared references and separate topics

Two replies can point to the same group announcement. Their distinct topic
IDs and senders matter when deciding which conversation to resume. The
following synthetic example keeps the reference and topic separate.

```rust
# #[cfg(feature = "channel")]
# fn example() -> Result<(), Box<dyn std::error::Error>> {
use larksuite_oapi_sdk_rs::channel::NormalizedMessage;
use larksuite_oapi_sdk_rs::events::im::P2MessageReceiveV1;
use serde_json::json;

let reply = |sender: &str, id: &str, topic: &str| -> Result<NormalizedMessage, Box<dyn std::error::Error>> {
    let event: P2MessageReceiveV1 = serde_json::from_value(json!({
        "sender": {"sender_id": {"open_id": sender}},
        "message": {
            "message_id": id, "parent_id": "om_announcement",
            "chat_id": "oc_group", "thread_id": topic,
            "message_type": "text", "content": "{\"text\":\"Question\"}"
        }
    }))?;
    Ok(NormalizedMessage::from_event(event)?)
};
let first = reply("ou_a", "om_a", "omt_a")?;
let second = reply("ou_b", "om_b", "omt_b")?;
assert_eq!(first.parent_id, second.parent_id);
assert_ne!(first.thread_id, second.thread_id);
assert_ne!(first.sender.user_id, second.sender.user_id);
# Ok(())
# }
# #[cfg(feature = "channel")]
# example().unwrap();
```

These values illustrate the policy decision. They do not establish which
fields the platform supplies in every chat. Choose how to scope sessions
by app, tenant, chat, topic and participant. The application decides when
to resume without a mention, how long to keep unattached files and who can
execute a command.

### Completion, retries and shutdown

With duplicate rejection enabled, the channel reserves each message ID
within its app and receiving tenant. Automatic dispatch records completion
only after every message handler and observer succeeds. A concurrent copy
returns a failure ACK without invoking handlers again. A failed enqueue,
handler error, unwind or cancellation releases the reservation. A completed
duplicate goes through rejection callbacks. Match `RejectEvent::reason`
in place of the former free-text `detail`. Read `RejectEvent::context`
and `event_key` together to identify the app, tenant and message.
A policy rejection is recorded immediately, even if its observer returns
an error. A failed identity lookup reports `RejectReason::IdentityUnavailable`
and permits another delivery.

Manual `accept_message(tenant, event)` performs no network I/O. Supply a
verified receiving tenant and a pinned or previously fetched identity.
Manual acceptance and policy rejection immediately record the message ID.
Missing context or identity leaves it available for another attempt.

HTTP returns 200 on success or 500 for a handler error or an unwinding
panic. WS sends a 200 ACK for success, with response data only for a
successful callback. A returned error produces a 500 ACK without data.
A caught panic produces no ACK. Neither failure mode guarantees redelivery.
Keep effects idempotent because earlier handlers can run again. Completed
deduplication entries are local and capacity bounded. Connection restarts
within the channel retain them. Use `control()` for
[shutdown and reconnect state](#websocket-callbacks-and-shutdown).
Process locks, readiness probes and stop decisions belong to the application.

## Message attachments

Use [IM uploads](im-chat-and-feed-groups.md#uploading-files-and-images)
to obtain a reusable `Attachment`. The old `UploadInput` and implicit path
uploads have been removed. Submit the resulting key separately and keep it
until delivery is confirmed. For an inbound resource, call
`attachment.download(&message.message_id)` and choose a
[complete stream or bounded buffer](im-chat-and-feed-groups.md#downloading-message-attachments).
Constructing a query performs no I/O.

## Replies

Use the [IM sender](im-chat-and-feed-groups.md#sending-and-forwarding-messages)
with any feature combination. The old `channel_messaging()` accessor and
forwarding methods on `Channel` have been removed.
Choose a new recipient or one of the three reply modes for every message.
A missing parent, format rejection, timeout or incomplete receipt stops that
operation. An application that wants a different destination or format can
start a new operation after it has established the outcome of the first one.

```rust,no_run
use larksuite_oapi_sdk_rs::service::im::{Destination, OutboundContent, SendMessage};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let client = LarkClient::builder("APP_ID", "APP_SECRET").build()?;
let request = SendMessage::new(
    Destination::reply_in_thread(&"om_parent_message".parse()?),
    OutboundContent::markdown("A reply that stays in the topic"),
).uuid("order-42-status");
let receipt = client.im().message.send(&request, &RequestOption::default()).await?;
let topic = receipt.thread_id();
# Ok(())
# }
```

## Message updates

Use `client.im().message.update` for an editable message and
`client.im().message.patch` for shared cards or published templates.
IM PATCH requires the original and replacement to be shared. See
[`examples/card_send.rs`](../examples/card_send.rs) for Card JSON delivery and
[`examples/card_action_handler.rs`](../examples/card_action_handler.rs) for
interactive callback responses.

```rust,no_run
use larksuite_oapi_sdk_rs::card::v1::{Card, CardDocument, Config, Div, Element, Header, Text};
use larksuite_oapi_sdk_rs::service::im::EditableContent;
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let client = LarkClient::builder("APP_ID", "APP_SECRET").build()?;
let message = client.im().message;
let card = CardDocument::new(
    Card::new()
        .config(Config::new().update_multi(true))
        .header(Header::new("Done"))
        .element(Element::Div(Div::new(Text::lark_md("Complete")))),
)?;

message
    .update(
        &"om_text_message".parse()?,
        &EditableContent::Text("Updated status".into()),
        &RequestOption::default(),
    )
    .await?;
message
    .patch(
        &"om_card_message".parse()?,
        &card,
        &RequestOption::default(),
    )
    .await?;
# Ok(())
# }
```

## Cards

Use `card::v1` or `card::v2` to build versioned Card JSON, and validate it with
their `CardDocument` types before sending. See [card action callbacks](#card-action-callbacks)
for delivery and the [Cards guide](cards.md) for typed actions, CardKit
and published templates.

## Drive comment notices

Register `on_p2_drive_notice_comment_add_v1` to receive typed comment notices.
The platform can send `file_token` and `file_type` inside `notice_meta` or at
event top level, and `is_mentioned` at either location. Use
`effective_file_token()`, `effective_file_type()`, and
`effective_is_mentioned()` on the event to handle both layouts. Nonempty nested
file fields take precedence; the top-level mention flag takes precedence even
when it is `false`. A missing mention flag stays `None`. The public fields
retain their original positions, including `visibility` and
`notice_meta.from_user_type`.

Before consuming, explicitly register the identity for
`drive.notice.comment_add_v1` with `POST /open-apis/drive/v1/user/subscription`,
using JSON `{"event_type":"drive.notice.comment_add_v1"}`. The existing
`GoCompatibilityEndpoint::PostDriveV1UserSubscription` supports this request;
`GetDriveV1UserSubscriptionStatus` queries its status. Use an explicit user
access token for the user identity or tenant access token for the bot identity,
with `docs:document.comment:read` and the corresponding console event configured.

The subscription is a durable relation for the app, identity, and event type,
and can be shared by multiple consumers. Creating a dispatcher or opening a
WebSocket does not register it. Do not automatically unsubscribe when one
consumer exits, as that can interrupt other consumers. A root comment's
`reply_id` can identify its first reply; notices for bot-participated threads
can arrive with `is_mentioned=false`, so avoid treating every notice as an @mention.
