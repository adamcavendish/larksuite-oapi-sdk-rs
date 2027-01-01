# API error diagnostics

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
If the deadline expires, the call returns `LarkError::ClientTimeout`.
A timeout after a write does not tell you whether the server applied it.

Each eligible retry gets its own budget. If the server has already returned
HTTP 429 or 504, a stalled diagnostic body preserves `RateLimited` or
`ServerTimeout` and any available diagnostic ID. Download and event streams
keep their own read policies once returned to the caller.

For [message writes](im-chat-and-feed-groups.md#request-policy), an
accepted UUID permits retries of a send, reply or forward at its original
destination. An omitted UUID limits delivery to one attempt. Typed methods
reject blank keys before I/O. Uploads, CardKit mutations, edits, reactions
and recalls are single submissions. Redirects return an HTTP error.
Treat a timeout or disconnect after submission as an unknown result.
Reconcile the write before choosing another operation. Apply a separate
deadline around multi-step work such as an upload followed by a send.

## Agent and Coworker conversations

[Agent v1](agent-conversations.md) and
[Coworker v1](coworker-conversations.md) preserve numeric platform rejections as
`LarkError::Api`, including JSON errors returned instead of an event stream.
Use `error.agent_failure()` to distinguish invalid data, unexpected HTTP
status or media type, interrupted reads, event size limits and open, idle or
total timeouts. `LarkError::Agent` carries the available HTTP status and
diagnostic ID. Add a case for this variant if you match `LarkError` exhaustively.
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
response bodies are omitted. The SDK still uses `LarkError::Registration`
for local setup and request failures. Callers that exhaustively match
`LarkError` need an arm for the new variant.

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
rejection, `LarkError::Api` keeps the numeric code and available diagnostic
ID. Its message contains the HTTP status and a recognized OAuth error name
or a generic reason. Descriptions and unrecognized names can contain credentials
and are omitted. A DPoP token returned to a Bearer caller produces
`LarkError::DPoPBinding`. Treat a lost refresh response as a possible rotation.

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

HTTP debug logs omit request and response bodies for user approval submissions,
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

For sensitive requests, a typed response that fails JSON decoding returns
`LarkError::Http` with a sanitized description, even on HTTP 2xx. When a
typed request returns a business error, use its numeric
code and available diagnostic ID. The SDK replaces server messages that
could echo private data. Treat successful responses and raw bytes as private
when adding application logs.

For [host changes](vc-meetings.md#handle-a-rejected-host-change), check the
outcome even when the call returns `Ok`. A `SetHostMeetingOutcome::Rejected`
contains the sanitized business error and the current host supplied by the
platform. Treat the host identity as private. The existing `set_host` method
continues to report business rejections through `LarkError::Api`.

## HTTP webhook panics

If a webhook handler panics and unwinds, the SDK returns HTTP 500 with
`{"msg":"Server Internal Error"}` and logs a fixed message. The process
panic hook may still print the panic value. See [HTTP webhook responses](events-and-channels.md#http-webhook-responses)
for the distinction between HTTP responses and WebSocket acknowledgements.

## WebSocket gateway failures

A [rejected WebSocket upgrade](events-and-channels.md#gateway-handshake-failures)
now produces `LarkError::Api` with the effective handshake status in
`CodeError::code` and the diagnostic ID when available. The message includes
the HTTP status and, for a 514 rejection, any numeric authentication code.
The SDK omits the handshake message and response body. Other connector
failures produce `LarkError::DialFailed` without the connector's raw error
text. Connection logs show only the gateway scheme, host and port.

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

## Source compatibility

Exhaustive matches on `LarkError` need an arm for
`LarkError::MailAttachmentDownload(_)`. Exhaustive patterns for
`service::mail::V1` must allow the `user_mailbox_template_attachment`,
`user_mailbox_draft`, `user_mailbox_label`, `user_mailbox_allow_sender`,
`user_mailbox_blocked_sender` and `user_mailbox_setting` fields.

Exhaustive matches on `LarkError` need an arm for
`LarkError::MessageResourceDownload { reason, status, log_id }`. The complete
IM stream reports invalid ranges, changed attachments and interrupted bodies
with a non-exhaustive `MessageResourceDownloadFailure` reason. Use
`error.message_resource_download_failure()` to borrow it. A platform
rejection decoded from a bounded JSON error body retains the numeric code
and available diagnostic ID in `LarkError::Api`. Neither error exposes file
keys, ETags or server messages.

Exhaustive matches on `LarkError` need an arm for
`LarkError::InvalidMinuteStatistics`. Only the optional
[`typed_statistics()` decoder](drive-files.md#reading-a-minutes-recording)
returns this error. The original statistics JSON remains available.

IM search pagination adds `LarkError::MissingPageToken` and
`LarkError::RepeatedPageToken`. Exhaustive matches on `LarkError` need
arms for both variants. Neither error includes the cursor.

Adding the public `CodeErrorInfo::message` field requires callers using exhaustive
struct literals to add `message: None` (or their diagnostic). Callers already
using `..Default::default()` need no changes:

```rust
use larksuite_oapi_sdk_rs::resp::CodeErrorInfo;

let info = CodeErrorInfo {
    log_id: Some("request-log-id".into()),
    ..Default::default()
};
```

Existing top-level `msg` values are unchanged; displayed errors may now contain
the more specific server diagnostic.
