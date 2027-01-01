# API error diagnostics

SDK operations return `Result<T, LarkError>`. Errors are owned, cloneable and
comparable. Use a wildcard when matching non-exhaustive public errors. The
[offline example](../examples/error_handling.rs) handles a write using the SDK
alone. No HTTP library or JSON parser is needed to classify a failure.

## Decide what to do next

Start with `error.submission_state()` when a write fails. This reports what
the SDK observed for that request. A batch or a workflow can have earlier
successful operations that still need reconciliation.

| State | What happened | Next step |
| --- | --- | --- |
| `NotSubmitted` | Validation, encoding, credential lookup or connection setup failed before the resource was sent. | Correct the input, check credentials or wait for connectivity. |
| `Rejected` | The resource returned an explicit business or HTTP rejection. | Inspect `api_code()` and `status()`. Apply only recovery rules documented for that operation. |
| `Unconfirmed` | The write may have taken effect. A timeout, body interruption or undecodable response can leave this outcome. | Look up the result. Reuse the original idempotency key if the operation supports replay. |
| `InvalidReceipt` | A success response missed a required field or contradicted an expectation. | Inspect the field and reconcile the result before resubmitting. |

IM [create](https://open.feishu.cn/document/server-docs/im-v1/message/create.md),
[reply](https://open.feishu.cn/document/server-docs/im-v1/message/reply.md),
[forward](https://open.feishu.cn/document/server-docs/im-v1/message/forward.md),
[merge forward](https://open.feishu.cn/document/server-docs/im-v1/message/merge_forward.md)
and [thread forward](https://open.feishu.cn/document/im-v1/message/forward-2.md)
define code `230049` as “The message is being sent.” A typed request that
returns this code reports `Unconfirmed`, even on HTTP 400 or 200. The error
retains the code, HTTP status and diagnostic ID. Wait and check delivery
before taking further action. Do not switch to a new idempotency key.

`is_retryable()` reports potentially transient failures. It grants no
permission to repeat a write. A read timeout can be transient while delivery
remains uncertain. `is_timeout()` covers local deadlines and HTTP 408 or 504.
`is_rate_limited()` checks HTTP 429. A workflow deadline may require a fresh
authorization flow.

`error.status()` is the actual HTTP status. `api_code()` is a nonzero platform
code, and `code_error()` borrows a business envelope when one exists.
`log_id()` returns a nonblank diagnostic identifier, with a request ID as a
fallback. Each accessor returns `None` when the information is unavailable.
Keep unfamiliar codes for investigation. HTTP 403 alone does not establish
which permission is missing.

`LarkError::Preflight` distinguishes a credential request failure from a
resource rejection. `Refresh { rejection, source }` retains the resource's
original rejection and the failed credential refresh. `Unconfirmed { prior,
source }` preserves the earlier uncertain write when a later attempt gives
a definite failure. Safe HTTP methods and recognized read-only POST operations
such as Task and IM search return the final error directly. Unclassified POST
requests retain any earlier delivery uncertainty. `cause()` and the status,
code and diagnostic accessors follow the final cause. Match the outer variant
to see the earlier failure.
Only `submission_state()` describes the whole resource request.

## Typed and raw responses

Leave `RequestOption::file_download` disabled for service methods that use
the shared REST JSON envelope decoder, including those that accept an empty
body. They reject download mode with `IllegalParam` (`Unsupported`) before
the transport looks up credentials or sends that request. Dedicated
download methods select the response mode automatically.

Ordinary and v2 typed responses reject a nonzero business code before
decoding `data`, even on HTTP 200. Generated response types and `JsonResp`
provide `into_data()?` when an application requires a value. Missing and null
`data` produce `MissingResponseField`. Present empty strings, arrays, false
and zero are preserved. Use `response.api_resp.missing_field("data.id")`
when a nested optional field is required by your application.

Operations returning `EmptyResp` or `EmptyRespV2` accept a zero-byte 2xx
response. Examples include deleting Directory employees or OKR progress
records and [deleting Base roles or toggling advanced permissions](base-v3-management.md#roles-and-advanced-permissions).
A nonempty body must decode as an OpenAPI envelope. Whitespace alone fails.
Other generated response types, including those with unit `()` data, require
their envelope unless the individual endpoint documents another contract.

Some buffered and streamed downloads preserve non-2xx responses for inspection. Check
`response.api_resp.check_status()?` before saving those bytes, then read
streams to completion and handle failures from `next_chunk()`. A successful
JSON file may be file content. Checked downloads follow the specific
endpoint's status and content requirements.

`raw_request` returns an `ApiResp` without general envelope validation.
Transport policies still apply, including gateway failures and managed token
handling. Call `check_status()?` before saving a raw download.

`raw_request_typed` normally decodes the envelope and leaves
`RawResponse::data` optional. Per-item failures in a successful batch remain
response data. On routes with the standard retry and redirect policy,
`file_download: true` skips decoding. The returned `ApiResp::raw_body` holds
the bytes and `RawResponse::data` is `None`. The synthetic zero code does
not confirm HTTP or business success. Call `check_status()?` on the
`ApiResp` before using the bytes. Routes with restricted replay still
decode JSON.

## Platform messages

For ordinary endpoints, `CodeError::msg` retains the original top-level
OpenAPI `msg`. The server may return a generic label there (such as
`invalid param`) and put the actionable diagnostic in `error.message`,
exposed as `CodeErrorInfo::message`.

Use `CodeError::effective_message()` for a human-readable diagnostic. It prefers
a nonempty nested message and otherwise returns `msg`. `CodeError` and
`LarkError::Api` use this message in their `Display` output, retaining the
numeric code and nested log ID. No CLI permission rewrites or hints are applied.
Use the numeric code, not displayed text, for programmatic error classification.

Missing, null, or non-string nested messages deserialize as `None` rather than
preventing the rest of the API error from being decoded. An empty string is
preserved but falls back to `msg`; whitespace-only strings are used unchanged.
`None` is omitted when serialized. Other structured fields, including permission
and field violations, retain their existing behavior. Message selection does
not change `success()`: only code zero denotes success.

Where an `ApiResp` is retained, `raw_body` provides the original response bytes,
including malformed message values that the typed representation ignores.
The typed REST request path classifies nonzero business codes as
`LarkError::Api` before decoding the success data. An `X-Tt-Logid` header
fills an absent or empty body log ID. If a non-success HTTP response carries
no usable business error, the HTTP error is returned even if the response
body is empty or non-JSON. On a successful HTTP response with no business error,
invalid response data normally returns `LarkError::Json`. Sensitive requests
use the error handling described below.

## Request timeouts

`LarkClient::builder(...).timeout(...)` defaults to 30 seconds per HTTP
attempt. For buffered OpenAPI responses, the SDK uses the time left after
sending the request and receiving the headers to read the entire body.
Use `error.transport()` to inspect `TransportError::Timeout`. Its phase
distinguishes connection setup, sending, reading, total HTTP time and
workflow deadlines. A body read retains the received HTTP status and ID.
A timeout after a write does not tell you whether the server applied it.

Each eligible retry gets its own budget. If the server has already returned
HTTP 429 or 504, a stalled diagnostic body preserves `TransportError::Status`
and any available header ID. The SDK reads at most 4 KiB to look for optional
gateway diagnostics within the remaining budget. Download and event streams
keep their own read policies once returned to the caller.

For [message writes](im-chat-and-feed-groups.md#request-policy), an
accepted UUID permits retries of a send, reply or forward at its original
destination. An omitted UUID limits delivery to one attempt. Typed methods
reject blank keys before I/O. Uploads, CardKit mutations, edits, reactions
and recalls are single submissions. Redirects return an HTTP error.
Treat a timeout or disconnect after submission as an unknown result.
Reconcile the write before choosing another operation. Apply a separate
deadline around multi-step work such as an upload followed by a send.

## IM media transfers

[Uploading an attachment](im-chat-and-feed-groups.md#uploading-files-and-images)
and sending it are independent operations. A source failure leaves the upload
`NotSubmitted`. Local file errors retain the I/O kind without the path.
With `messaging`, `UploadReaderStopped` reports a worker panic or cancellation,
and `UploadSourceRequest` identifies an external URL request. Its HTTP status
describes the external server. A successful upload with a missing or invalid
image or file key yields `InvalidReceipt`. Save a valid key before sending.

On a complete download, use `message_resource_download_failure()` for
protocol and collection failures. `ByteLimit { max_bytes }` indicates that
the declared or observed size exceeded the caller's cap. `AllocationFailed`
means that the buffer could not grow. Discard partial data on any failure.

## Agent and Coworker conversations

[Agent v1](agent-conversations.md) and
[Coworker v1](coworker-conversations.md) preserve numeric platform rejections as
`LarkError::Api`, including JSON errors returned instead of an event stream.
Use `error.agent_failure()` to distinguish invalid data, unexpected HTTP
status or media type, interrupted reads, event size limits and open, idle or
total timeouts. `LarkError::Agent` carries the available HTTP status and
diagnostic ID.
Existing transport errors such as rate limiting and gateway timeouts still
apply. The application checks business failures *inside* SSE frames.

[File uploads](agent-conversations.md#upload-a-file-and-send-it-in-a-message)
also redact echoed metadata from errors. Treat raw response bodies as private.
Reuse the upload UUID if you decide to retry after a timeout.

After [archiving a session](agent-conversations.md#rename-or-archive-a-session),
dependent calls can return platform code `404001`. The SDK preserves the code
and diagnostic ID while redacting echoed conversation data. After a timeout
on a rename or archive request, check the session before resubmitting.

## App registration

The [app registration example](../examples/app_registration.rs) waits for a
client ID and secret. A rejected begin response never reaches the QR callback.
During polling, the SDK checks for rejection before switching platforms or
returning credentials. A successful response must have a 2xx HTTP status, an
absent or zero platform code, no OAuth error and both credentials. A final
tenant brand, when present, must agree with the issuing platform.

Match `LarkError::RegistrationFailed` to inspect `reason`, the HTTP `status`,
the nonzero platform `code` and the available `log_id`. Server messages and
response bodies are omitted. Use `registration_failure()` to inspect the
classification through SDK context. Local setup and request failures use
the same parameter, I/O and transport errors as other SDK methods.

```rust
use larksuite_oapi_sdk_rs::{LarkError, registration::RegistrationFailure};

fn registration_advice(error: &LarkError) -> &'static str {
    match error {
        LarkError::RegistrationFailed { reason: RegistrationFailure::Denied, .. } =>
            "Registration was denied. Stop polling.",
        LarkError::RegistrationFailed { reason: RegistrationFailure::Expired, .. } =>
            "Start a new registration to get a fresh verification link.",
        LarkError::RegistrationFailed { reason: RegistrationFailure::BrandMismatch, .. } =>
            "Check the issuing platform before registering again.",
        _ => "Check the available diagnostics before trying again.",
    }
}
```

The QR callback receives the first positive lifetime in seconds from
`expire_in` or the legacy `expires_in`, defaulting to 600 seconds.
The first poll is immediate. An `authorization_pending` reply keeps polling,
and `slow_down` adds five seconds to the interval. Neither can supply final
credentials. A switch to Lark triggers one immediate poll. All waits, requests
and response reads share the original deadline. Local expiry has no HTTP
status, platform code or log ID.

## User device login and Bearer refresh

[Device authorization and Bearer grants](oauth-sso.md#device-authorization-flow)
use structured OAuth fields to decide when to continue polling. For an OAuth
rejection, inspect `oauth_rejection()` for the recognized OAuth name,
`api_code()` for an optional platform code and `status()` for HTTP status.
`OAuthRejection::Unspecified` covers unknown reasons. Descriptions, challenge
URLs, hints and unrecognized names can contain credentials and are omitted.
`DPoPGrant` means the returned grant cannot use the expected binding.
`DPoPProof` reports proof or local key failures. Use `dpop()` for either.
Treat a lost refresh response as a possible rotation.

## Mail body decoding

Use `error.mail_body_decode_failure()` to distinguish Base64URL errors from
invalid decoded UTF-8. `LarkError::MailBodyDecode` identifies the affected
field without retaining the original body or the offending byte.

## Mail attachment downloads

[Attachment link lookups](mail-v1-messages.md#download-message-and-template-attachments)
can return individual failures alongside valid links. Check the response
data even when the platform call succeeds.

For the separate byte download, an invalid HTTPS URL returns
`LarkError::IllegalParam`. Use `error.mail_attachment_download_failure()`
to inspect a `MailAttachmentDownloadFailure`. It distinguishes request
failure, timeout, unexpected HTTP status, a file exceeding `max_bytes`
and an incomplete body. Errors omit signed URLs, response headers and
file contents. A failed attempt may still consume a use of the link.

## Sensitive requests

The [typed service operations](typed-service-operations.md) use route
templates in transport diagnostics, including when called through the
raw API or Go compatibility bridge. Failure messages omit request bodies,
server echoes and path identifiers. Keep successful payloads private.

Formatting `RequestOption`, `ApiReq`, its parameter and body types, or a
webhook envelope with `Debug` omits credentials, headers, routes and payloads.
Token exchange, registration, application secrets and password fields also
stay out of `Debug` on the corresponding SDK credential types.
`ApiResp` retains the HTTP status and `RawResponse<T>` retains the platform
code without formatting `T`. The Go compatibility bridge and download
wrappers omit decoded data, file names and bytes. Formatting a stream does
not consume it.

These limits apply to the wrappers. Direct field access, serialization,
`JsonValue` and application-specific event or response data can still expose
private values. Log only the fields you intend to share. For failures,
use `LarkError::status`, `api_code` and `log_id` for diagnostics.

When HTTP body logging is enabled for other routes, the JSON formatter
filters known credential keys at any depth, including `secret`, `password`,
`verification_token`, `encryption_key` and `user_access_token`. Arbitrary
field names, text bodies and opaque strings can still carry sensitive data.
Only enable body logging for traffic you control.

HTTP debug logs omit request and response bodies for Auth v3, Authen v1
and OAuth token exchanges, user approval submissions,
[calendar event creation, updates, details, lists and meeting relations](events-and-channels.md#creating-and-reading-calendar-events),
[calendar deletions and replies](events-and-channels.md#deleting-events-and-replying-to-invitations),
[calendar views and recurring series](events-and-channels.md#reading-calendar-occurrences),
[attendee changes, lists and invited chat members](events-and-channels.md#managing-event-attendees),
event card searches and share links,
[time suggestions, room searches and availability checks](events-and-channels.md#scheduling-meetings-and-checking-rooms),
[Per-user bot menus](bot-menus.md),
Contact user searches, [IM message reads, writes and attachments](im-chat-and-feed-groups.md#request-policy),
CardKit card and instance mutations, Docx raw content and Application scope lists,
[attendance task queries, statistics, views and report deletion](attendance-user-tasks.md),
[Mail folder operations, label reads and label creation](mail-v1-messages.md#mailbox-folders-and-labels),
[Mail sender lists](mail-v1-messages.md#allowed-and-blocked-senders),
[automatic replies and image links](mail-v1-messages.md#automatic-replies),
[Mail message changes and Trash](mail-v1-messages.md#change-labels-move-messages-or-send-them-to-trash),
[Mail thread changes and Trash](mail-v1-threads.md),
[Mail recall requests and progress](mail-v1-messages.md#recall-a-delivered-message),
[Mail drafts and scheduled sends](mail-v1-drafts.md),
[Mail sends, delivery status, message lists, details, batch reads, searches and attachment link lookups](mail-v1-messages.md),
[IM attachment downloads](im-chat-and-feed-groups.md#downloading-message-attachments),
[IM v2 chat searches](im-chat-and-feed-groups.md#searching-visible-chats),
[IM message searches and reaction batches](im-chat-and-feed-groups.md#searching-messages),
[IM chat member lists](im-chat-and-feed-groups.md#listing-users-and-bots-in-a-chat),
[OKR comments](okr-comments.md), [personal flags](im-chat-and-feed-groups.md#personal-flags),
[feed shortcuts](im-chat-and-feed-groups.md#feed-shortcuts), personal profile queries,
[VC exports, ACS photos and CoreHR file downloads](file-downloads.md),
[CoreHR onboarding, severance pay, department and probation searches](corehr-workflows.md),
[Drive file history and downloads](drive-files.md#file-history-and-version-downloads),
[Drive root folder lookups, Wiki moves to Drive and Wiki task reads](drive-files.md#moving-from-wiki-to-drive),
[Wiki space and node deletions](drive-files.md#deleting-wiki-nodes-and-spaces),
[Drive document moves into Wiki](drive-files.md#moving-drive-documents-into-wiki),
[media preview results and downloads](drive-media-preview.md),
[version restores and deletions](drive-files.md#restoring-and-deleting-file-versions),
[Drive access requests](drive-files.md#requesting-access),
[secure label lists and updates](drive-files.md#secure-labels),
Drive quota details, file title updates, new comments, Mindnote node reads and edits,
[Minutes uploads](drive-files.md#generate-minutes-from-a-drive-file),
[Minutes clip submissions](drive-files.md#create-a-minutes-clip),
[Minutes details, media links and viewing statistics](drive-files.md#reading-a-minutes-recording),
[VC recording lookups](vc-meetings.md#find-a-minutes-recording),
[Admin AI usage logs](admin-ai-usage.md),
[Minutes searches](drive-files.md#searching-minutes),
[AI artifact reads](drive-files.md#reading-minutes-artifacts),
[transcript downloads and reads](drive-files.md#download-a-minutes-transcript),
[speaker lists and transcript edits](drive-files.md#editing-a-minutes-transcript),
[access requests](drive-files.md#requesting-access-to-minutes) and
[title, summary and to-do edits](drive-files.md#editing-minutes),
[whiteboard exports](whiteboard-export.md),
[VC meeting searches, details, notes and transcripts](vc-meetings.md),
[VC invitations, participant removals and host changes](vc-meetings.md#check-participant-and-host-changes),
[VC bot invitations and meeting termination](vc-bots.md#inviting-participants-and-ending-a-meeting),
[Spark role reads](spark-apps.md#read-application-roles)
and [role and membership changes](spark-apps.md#manage-roles-and-membership),
[Spark automation triggers and webhook credentials](spark-apps.md#manage-automation-triggers),
[Spark OpenAPI key reads and writes](spark-apps.md#manage-openapi-keys),
[Spark environment variable reads](spark-apps.md#list-environment-variables)
and [writes](spark-apps.md#set-or-delete-environment-variables),
[Spark database environment creation and recovery](spark-apps.md#create-a-development-database-and-preview-recovery),
[Spark table exports and imports](spark-apps.md#export-and-import-table-data),
[Spark runtime cache operations](spark-apps.md#read-and-invalidate-the-runtime-cache),
[Spark runtime logs and traces](spark-apps.md#search-online-logs-and-traces),
[Spark runtime metrics](spark-apps.md#query-runtime-metrics),
[Spark availability changes](spark-apps.md#manage-product-availability),
[release node updates](spark-apps.md#report-an-external-release-decision),
[usage and credit reads](spark-apps.md#read-usage-and-ai-credits),
[Spark app analytics](spark-apps.md#query-app-analytics),
[Spark source map lookups](spark-apps.md#resolve-javascript-stack-traces),
[Task and task list searches and related tasks](task-search.md),
Task agent writes, [Base v3 schema reads](base-v3-schema.md),
[Base documents, sidebar blocks, roles and advanced permissions](base-v3-management.md),
[attachments and shared records and forms](base-v3-management.md#record-attachments),
[table, field and button writes and copy status queries](base-v3-tables.md),
[view lifecycle and configuration writes](base-v3-views.md) and the
[Base v3 record](base-v3-records.md) methods `batch_get`, `list_history`,
`create`, `update`, `batch_create`, `batch_update` and `batch_delete`. SDK logs use
path templates for the Calendar, Contact, IM, OKR, Profile, Drive, Wiki, Mindnote, Minutes,
Board, VC, CoreHR, Spark and Base routes listed here and for Task searches and related
task reads to protect path IDs, names and document tokens.
These protections also apply to raw requests, including paths with literal
or percent-encoded dot segments.

For sensitive requests, JSON failures omit source text and positions.
`TransportError::InvalidResponse` identifies the operation, and
`error.json_error()` gives the conversion category. Specialized protocols
such as Agent use their own classifications. When a typed request returns
a business error, use its numeric
code and available diagnostic ID. The SDK replaces server messages that
could echo private data. Treat successful responses and raw bytes as private
when adding application logs.

For [host changes](vc-meetings.md#handle-a-rejected-host-change), check the
outcome even when the call returns `Ok`. A `SetHostMeetingOutcome::Rejected`
contains the sanitized business error and the current host supplied by the
platform. Treat the host identity as private. The existing `set_host` method
continues to report business rejections through `LarkError::Api`.

## Card callback errors

Inside a [card callback](events-and-channels.md#card-action-callbacks),
inspect `error.event()` for `EventError::CallbackField { field, reason }`.
`CallbackFieldIssue::Missing` and `Null` distinguish omitted inputs from
explicit nulls. The `Expected…` variants identify a wrong wire type.
`Decode` means a supported input failed to deserialize into the requested
application type. The error identifies the protocol field and omits the
input, form keys and deserializer text.

A business refusal can return a warning or error toast. Returning an
application error instead produces a sanitized failure response. A local
`CardCallbackTimeout` is a deadline failure and carries no replay guarantee.
Check durable application state before repeating a side effect.

## HTTP webhook panics

If a webhook handler panics and unwinds, the SDK returns HTTP 500 with
`{"msg":"Server Internal Error"}` and logs a fixed message. The process
panic hook may still print the panic value. See [HTTP webhook responses](events-and-channels.md#http-webhook-responses)
for the distinction between HTTP responses and WebSocket acknowledgements.

## WebSocket gateway failures

A [rejected WebSocket upgrade](events-and-channels.md#gateway-handshake-failures)
produces `EventError::Handshake` with the HTTP status, optional gateway
status, optional authentication code and available diagnostic ID. A
missing gateway status stays absent. Other connector failures use
`EventError::WebSocket` with the operation and reason. The SDK omits
handshake messages, response bodies and connector error text.
`EventError::ReconnectExhausted` retains the last SDK error. Inspect
`event()` for reconnect context and `cause()` for the underlying failure.

## WebSocket AppSecret and ClientAssertion failures

[Endpoint discovery](events-and-channels.md#appsecret-and-clientassertion-endpoint-discovery)
reports platform rejections as `LarkError::Api` with the numeric code and
available diagnostic ID. The SDK omits server messages, response bodies
and assertion provider error text. A provider can return an API error with
the same code as a terminal bootstrap rejection. The provider failure
remains eligible for retry. Keep credentials out of provider log IDs.

## WebSocket tenant token failures

[Tenant token endpoint discovery](events-and-channels.md#connect-with-a-tenant-access-token)
returns `LarkError::IllegalParam` from `start()` for a blank AppID before
calling the token provider. During automatic reconnects, an invalid token
value stops the client with `LarkError::Token`. A terminal platform rejection
stops it with `LarkError::Api`, preserving the numeric code and available
diagnostic ID. The callback and return value omit the token and server text.

For [DPoP discovery](events-and-channels.md#discover-the-gateway-with-a-dpop-bound-tenant-token),
conflicting providers, manual credential headers or a domain with a query
or fragment return `LarkError::IllegalParam` before credential lookup.
Binding lookup errors follow the provider retry policy. A local clock or
proof-target failure reports `LarkError::DPoPProof` and stops automatic
reconnects before sending the request. The SDK omits clock error text.

## Migrating from 0.4

| Previous surface | Current API | Application action |
| --- | --- | --- |
| `Http(aioduct::Error)`, `DialFailed` | `transport()` and `TransportError::{Connection, Body, Redirect, Status}` | Read the connection or body reason and optional I/O kind and OS code. WebSocket failures use `event()`. |
| `RateLimited`, `ServerTimeout`, `ClientTimeout` | `is_rate_limited()`, `is_timeout()`, `status()` and `TransportError::Timeout` | Check delivery before replay, including after a 504. |
| `MaxRetries` | Final error, possibly wrapped by `Unconfirmed` | Inspect the cause and reconcile uncertain attempts. |
| `Json(serde_json::Error)` | `json_error()` exposes `JsonPhase` and `JsonCategory` | Fix an encoding failure before sending. Treat a lost receipt as uncertain. |
| `IllegalParam(String)` | `IllegalParam(ParameterError)` with `field` and `kind` | Correct the indicated input. Construct local errors with `missing_parameter` or `invalid_parameter`. |
| `Api` or a `CodeError` literal | `code_error()`, `api_code()`, `log_id()` and `CodeError::new(code, msg)` | Use `with_log_id` to add a known ID. HTTP metadata is separate from the serialized envelope. |
| `Token(String)`, `ClientAssertion`, `AccessTokenError` | `token_error()` and `oauth_rejection()` | Check the provider, grant or credential cache. Provider error text is omitted. |
| `DPoPBinding` or a foreign proof serialization error | `dpop()`, `DPoPProof`, `DPoPGrant` and `JsonError` | Inspect the binding or key before attempting a new grant. |
| `Registration(String)`, `RegisterAppError` | `registration_failure()` and common parameter, I/O or transport errors | Check denial and expiry before restarting. |
| `Event(String)`, `Crypto(String)` | `event()` with `EventError` | Distinguish authentication, decryption, payload, handler and WebSocket failures. Propagate `EventResp::success(value)?`. |
| `ExportAppError` | `InvalidSparkArchive`, `Api` or a transport failure | Use [export diagnostics](spark-app-export.md) without a raw prefix, response headers or echoed text. |
| `file_by_path` and `SlideImage::decode` returning foreign errors | `Io(IoError)` and `InvalidBase64(Base64Failure)` | Check the OS code or encoding category. File paths and offending bytes are omitted. |

`CodeError` is now non-exhaustive. Replace an external struct literal,
including a literal with `..Default::default()`, with `CodeError::new(code,
msg)`. Add `..` when destructuring the error. The SDK records the HTTP
status, recognized OAuth rejection and pending delivery separately from
the JSON envelope. Serializing and reading an error back loses that local
context. The raw `ApiResp` fields remain `status_code`, `header` and
`raw_body`. Its `check_status()` now reports a typed transport error.

```rust
use larksuite_oapi_sdk_rs::{CodeError, LarkError};

let error = LarkError::from(CodeError::new(40001, "invalid input").with_log_id("example"));
if let Some(CodeError { code, .. }) = error.code_error() {
    assert_eq!(*code, 40001);
}
assert_eq!(error.status(), None);
assert_eq!(error.log_id(), Some("example"));
```

The Agent, Mail and IM download accessors remain available.
`message_resource_download_failure()` distinguishes invalid ranges,
changed files and interrupted bodies. `InvalidMinuteStatistics` leaves the
original statistics available. `MissingPageToken` and `RepeatedPageToken`
stop a stalled traversal without exposing its cursor.

### Validators and provider contracts

Offline Card JSON validators retain their validation errors. A failed
template or action serializer returns `CardSerialization` with the field
and the `json_error()` category. The SDK omits the serializer's text.
The
`WebhookCredentialsProvider` boundary uses the payload-free
`WebhookCredentialsError` marker. `DPoPClock` and `DPoPKeyStore` return
`DPoPError`. Low-level custom WebSocket connectors keep their WebSocket
library signatures. The SDK converts these failures at the boundary.
Token and assertion providers should put only public diagnostic IDs in
error fields. Keep secrets, paths and response bytes out of application logs.
