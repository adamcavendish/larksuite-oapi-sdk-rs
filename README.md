# larksuite-oapi-sdk-rs

[![Crates.io](https://img.shields.io/crates/v/larksuite-oapi-sdk-rs)](https://crates.io/crates/larksuite-oapi-sdk-rs)
[![Docs](https://docs.rs/larksuite-oapi-sdk-rs/badge.svg)](https://docs.rs/larksuite-oapi-sdk-rs)
[![CI](https://github.com/adamcavendish/larksuite-oapi-sdk-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/adamcavendish/larksuite-oapi-sdk-rs/actions/workflows/ci.yml)
[![MIT licensed](https://img.shields.io/badge/license-MIT-blue.svg)](./LICENSE)

Non-official, Tokio-native Rust SDK for Lark / Feishu (飞书) Open Platform
APIs, bots, events, WebSockets, and interactive cards. It follows the official
[Go SDK](https://github.com/larksuite/oapi-sdk-go) closely while providing
idiomatic Rust configuration, typed REST resources, event handling, and optional
WebSocket, Axum, and channel integration.

## Build with Lark / Feishu

- **Build a bot:** receive typed message events and reply through the IM API.
- **Receive events:** use WebSocket long connections without a public callback
  URL, or verify and dispatch HTTP webhooks.
- **Automate Open Platform workflows:** use typed REST resources for messages,
  calendars, documents, Base, approvals, and more.

New to the platform? Start with the
[build a Lark / Feishu bot tutorial](docs/tutorial-build-a-feishu-bot.md). It
creates a bot that replies to received messages over a WebSocket long
connection.

## Highlights

- Tenant, user, app, and marketplace token acquisition with configurable
  caching and retry behavior.
- Opt-in DPoP proofs for app registration, OAuth token issuance, and resource
  requests, with application-owned key storage and rotation.
- Typed REST resources with query inputs, upload/download helpers, and lazy
  iterators for supported paginated endpoints.
- Raw requests and a Go compatibility bridge for callers that want to
  supply their own request bodies and decode responses directly.
- Webhook event dispatch with signature verification and encrypted payload
  decryption.
- Optional WebSocket long connections, Axum handlers, tenant-scoped channel
  admission and resumable message delivery.

## Enterprise gateway routing

For endpoint-dependent routing, configure
`LarkClientBuilder::platform_url_resolver` with a trusted, local
`PlatformUrlResolver`. See [the gateway example](examples/platform_gateway.rs).
It runs after API/OAuth URL construction and before DPoP signing, including
uploads, streaming downloads, and WebSocket bootstrap/user-binding HTTP calls.
OAuth assertion audiences remain unchanged. Server-returned WebSocket connection
URLs are not resolved.
External downloads, pre-signed URLs, and server-returned links are not resolved.
Standalone app registration accepts the same resolver through
`registration::register_app_with_url_resolver`.

The resolver receives full platform URLs and controls where platform credentials
are sent. Return only HTTP(S) URLs without userinfo or fragments, and avoid
sensitive details in resolver errors. With a resolver configured, HTTPS
redirect downgrades and cross-origin body replay are blocked; cross-origin
GET/HEAD redirects strip credentials. DPoP requests return redirect responses
without following them; registration requests reject redirects. Proofs and
device-code forms are not replayed. Request diagnostics omit URL queries,
userinfo, and fragments; routed request/response bodies are omitted from debug
logs.

## Install

```toml
[dependencies]
larksuite-oapi-sdk-rs = "0.5.0"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

The minimum supported Rust version is 1.95.0. The Quick Start uses Tokio's
`#[tokio::main]` macro.

The HTTP client uses the ring provider for rustls. To choose a different
process-wide default, install it before calling `LarkClient::builder(...)`.
Otherwise the SDK installs ring. Since 0.23.48, rustls deprecates the ring
provider constructor because ring lacks post-quantum algorithms. The HTTP
client keeps its explicit provider regardless of the process default.

Upgrading from 0.4? Start with the [0.5 migration guide](docs/migration-0.5.md)
for changed signatures, message delivery guarantees and feature selection.
For older versions, first review the [0.4 upgrade notes](#migration-from-03).

## Quick Start

See the [identifier migration guide](docs/identifiers.md) for the 0.5
changes to message, chat, user, resource, card and document IDs.

Build a client once, then call a typed resource. The SDK handles tenant-token
acquisition and request authentication for this endpoint.

```rust,no_run
use larksuite_oapi_sdk_rs::service::im::{Destination, OutboundContent, Recipient, SendMessage};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = LarkClient::builder("APP_ID", "APP_SECRET").build()?;
    let request = SendMessage::new(
        Destination::Create(Recipient::Chat("CHAT_ID".parse()?)),
        OutboundContent::text("Hello from Rust"),
    );
    let receipt = client.im().message.send(&request, &RequestOption::default()).await?;
    println!("Message accepted (HTTP {})", receipt.api_resp().status_code);
    Ok(())
}
```

Use `LarkClient::builder` to set a base URL, timeout, attempt limit, token cache,
custom headers, marketplace mode, helpdesk credentials, or a JWT client
assertion provider. See [`examples/client_config.rs`](examples/client_config.rs)
for the complete setup.

For requests that allow retries, `max_attempts` includes the first resource
request and defaults to 2. When migrating from `max_retries(n)`, keep the same
positive value. Use `max_attempts(1)` to disable SDK retries. Zero now fails
at build time. Single-attempt writes keep their limit regardless of this
setting. IM downloads can still set `max_resume_attempts(0)` to disable
interrupted body recovery.

If the platform rejects an SDK-managed app or tenant token and
another attempt remains, the SDK checks for a newer cached token or requests
a replacement once. An unchanged token or a second rejection stops the retry.
If you provide a token in `RequestOption`, handle its rejection in your
application. The SDK never switches identities or replays a request in
response to rejection of a caller-supplied token.

Platform HTTP requests made by `LarkClient` (including authentication and
DPoP) and standalone app registration honor `HTTP_PROXY`, `HTTPS_PROXY` and
`NO_PROXY`. Uppercase values take precedence over lowercase ones. Set these
before constructing the client or starting registration. Without proxy settings,
requests connect directly. With `UploadSource::Url` the SDK fetches the
external file directly, without redirects or a system proxy. The subsequent
upload uses the platform client. WebSockets use a separate connector.

## Common Flows

| Need | Start here |
| --- | --- |
| Build a first Lark / Feishu bot | [Tutorial: build a Lark / Feishu bot](docs/tutorial-build-a-feishu-bot.md) |
| Call a typed REST endpoint | [`examples/send_message.rs`](examples/send_message.rs) or [generated examples](examples/README.md) |
| Create, read and delete per-user bot menus | [Bot menus](docs/bot-menus.md) |
| Manage Agent conversations, stream replies and read history | [Agent conversations](docs/agent-conversations.md) |
| Call an uncovered endpoint | [`examples/raw_api.rs`](examples/raw_api.rs) |
| Find meetings and read notes | [Meeting search, notes and transcripts](docs/vc-meetings.md) |
| Check invitation, removal and host change results | [Meeting operations](docs/vc-meetings.md#check-participant-and-host-changes) |
| Control VC meeting bots | [VC meeting bots](docs/vc-bots.md) |
| Filter or delete Spark apps | [Spark apps](docs/spark-apps.md) |
| List Spark environment variables | [Spark environment variables](docs/spark-apps.md#list-environment-variables) |
| Set or delete Spark environment variables | [Spark environment variable writes](docs/spark-apps.md#set-or-delete-environment-variables) |
| Search Spark runtime logs and inspect traces | [Spark logs and traces](docs/spark-apps.md#search-online-logs-and-traces) |
| Query Spark requests, latency, CPU and memory | [Spark runtime metrics](docs/spark-apps.md#query-runtime-metrics) |
| Track Spark users and page views | [Spark app analytics](docs/spark-apps.md#query-app-analytics) |
| Map Spark JavaScript errors to source locations | [Spark stack traces](docs/spark-apps.md#resolve-javascript-stack-traces) |
| Query or enable Spark business features | [Spark business features](docs/spark-features.md) |
| Export Spark app source | [Spark app export](docs/spark-app-export.md) |
| Browse shared Spark app source files | [Spark app source browsing](docs/spark-page-source.md) |
| Manage Spark app releases | [Spark app releases](docs/spark-app-export.md#spark-app-releases) |
| Manage Spark cloud sessions | [Spark cloud sessions](docs/spark-sessions.md) |
| Preview or apply Spark database schema changes | [Spark database migration](docs/spark-db-migration.md) |
| Read Spark database audit events | [Spark database audit](docs/spark-db-audit.md) |
| Use OAuth-bound DPoP credentials | [DPoP](docs/dpop.md) |
| Interpret API error diagnostics | [API errors](docs/api-errors.md) |
| Download VC exports, ACS photos and CoreHR files | [File downloads](docs/file-downloads.md) |
| Manage Mail messages, sender lists and automatic replies | [Mail messages](docs/mail-v1-messages.md) |
| Read or modify Mail conversations | [Mail user-mailbox threads](docs/mail-v1-threads.md) |
| Find and download a ready file preview | [Drive media previews](docs/drive-media-preview.md) |
| Ask a Drive owner for view or edit access | [Requesting access](docs/drive-files.md#requesting-access) |
| Read Minutes details, media links and viewing statistics | [Minutes recordings](docs/drive-files.md#reading-a-minutes-recording) |
| Download a Minutes transcript as TXT or SRT | [Transcript downloads](docs/drive-files.md#download-a-minutes-transcript) |
| Request Minutes access for a user or app | [Requesting access to Minutes](docs/drive-files.md#requesting-access-to-minutes) |
| Edit a Minutes title, AI summary or to-do list | [Editing Minutes](docs/drive-files.md#editing-minutes) |
| List and reassign Minutes speakers or replace transcript words | [Transcript edits](docs/drive-files.md#editing-a-minutes-transcript) |
| List and update Drive secure labels | [Secure labels](docs/drive-files.md#secure-labels) |
| Resolve Drive object metadata by token | [Drive token lookup](docs/drive-token-lookup.md) |
| Look up the Drive root, move a Wiki node to Drive and check its status | [Moving from Wiki to Drive](docs/drive-files.md#moving-from-wiki-to-drive) |
| Manage Unified KMS autonomous keys | [Unified KMS](docs/unified-kms.md) |
| Discover or manage BaseApps | [`examples/base_v3_app_read.rs`](examples/base_v3_app_read.rs) and [Base v3 application mode](docs/base-v3-apps.md) |
| Manage Base dashboards or dashboard blocks | [Base v3 dashboards](docs/base-v3-dashboards.md) |
| Read or update Base dashboard or form sharing | [Base v3 sharing](docs/base-v3-sharing.md) |
| Manage Base v3 forms and questions | [Base v3 forms](docs/base-v3-forms.md) |
| Manage Base workflows or visible fields | [Base workflows](docs/base-v3-workflows.md) and [Base visible fields](docs/base-visible-fields.md) |
| Configure a Base field extension or share records | [Base v3 field extensions and record share links](docs/base-v3-field-extensions.md) |
| Read or update modern Docx content | [`examples/docs_ai_fetch.rs`](examples/docs_ai_fetch.rs) and [Docs AI document content](docs/docs-ai.md) |
| Read, edit, or render Slides AI presentations | [`examples/slides_ai_read.rs`](examples/slides_ai_read.rs), [`examples/slides_ai_render.rs`](examples/slides_ai_render.rs), and [Slides AI presentation content](docs/slides-ai.md) |
| Exchange or refresh OAuth tokens | [`examples/authen_oauth.rs`](examples/authen_oauth.rs) and [OAuth SSO guide](docs/oauth-sso.md) |
| Use marketplace ClientAssertion authentication | [Marketplace ClientAssertion guide](docs/marketplace-client-assertion.md) |
| Join a shared calendar event | [Events, WebSockets, and channels](docs/events-and-channels.md#calendar-share-token-joins) |
| Create an event with an idempotency key and read meeting details | [Calendar events](docs/events-and-channels.md#creating-and-reading-calendar-events) |
| Write Markdown, attachments and check-in settings | [Calendar event updates](docs/events-and-channels.md#writing-descriptions-attachments-and-check-in-settings) |
| Read an agenda or page through a recurring series | [Calendar occurrences](docs/events-and-channels.md#reading-calendar-occurrences) |
| Delete an event, clear one exception or reply to an invitation | [Calendar deletion and RSVP](docs/events-and-channels.md#deleting-events-and-replying-to-invitations) |
| Invite and remove attendees or read room forms | [Calendar attendees](docs/events-and-channels.md#managing-event-attendees) |
| Receive webhook events | [`examples/event_handler.rs`](examples/event_handler.rs) |
| Send a validated interactive card | [`examples/card_send.rs`](examples/card_send.rs) and [Cards guide](docs/cards.md) |
| Stream a CardKit document | [`examples/cardkit_stream.rs`](examples/cardkit_stream.rs) and [Cards guide](docs/cards.md) |
| Send a published Card Builder template | [`examples/card_template_send.rs`](examples/card_template_send.rs) and [Cards guide](docs/cards.md) |
| Handle interactive card callbacks | [`examples/card_action_handler.rs`](examples/card_action_handler.rs) |
| Run a WebSocket event client | [`examples/ws_client.rs`](examples/ws_client.rs) with `ws` enabled |
| Upload an IM attachment | [`examples/im_upload_download.rs`](examples/im_upload_download.rs) with `messaging` for local files. Byte uploads work with default features. |
| Save a complete IM attachment | [`examples/im_stream_download.rs`](examples/im_stream_download.rs) and the [IM guide](docs/im-chat-and-feed-groups.md#downloading-message-attachments) |
| Split text or Markdown and resume a [long message](docs/long-messages.md) | [`examples/channel_send.rs`](examples/channel_send.rs) with `messaging` enabled |
| Normalize channel messages | [`examples/channel_normalize.rs`](examples/channel_normalize.rs) with `channel` enabled |
| Search bots or work with OKRs | [`examples/bot_search.rs`](examples/bot_search.rs) and [`examples/okr_v2.rs`](examples/okr_v2.rs) |
| Read OKR drafts | [OKR draft reads](docs/okr-drafts.md) |

## Webhook authentication and rotation

Token-only HTTP webhooks now validate explicitly configured verification tokens
before dispatch, including missing or invalid challenge tokens.
`skip_sign_verify` does not bypass these token checks. Both event and legacy card
handlers support a local `WebhookCredentialsProvider` snapshot for credential
rotation without rebuilding handlers. Trusted WebSocket delivery remains
independent of HTTP webhook credentials. See
[the authentication and rotation contract](docs/events-and-channels.md#http-webhook-authentication-and-credential-rotation)
and [the event example](examples/event_handler.rs).

## Guides

- [Tutorial: build a Lark / Feishu bot](docs/tutorial-build-a-feishu-bot.md):
  create a WebSocket-connected bot that receives and replies to messages.
- [Typed service operations](docs/typed-service-operations.md) maps 97 HTTP
  routes to Rust methods and supported token types.
- [Agent](docs/agent-conversations.md) and [Coworker](docs/coworker-conversations.md)
  cover session creation, conversation history and streaming replies.
- [Go service and event compatibility](docs/go-compatibility.md): raw
  requests, the compatibility bridge, and deterministic Go-to-Rust checks.
- [Cards](docs/cards.md): versioned Card JSON, CardKit streaming, published
  Card Builder templates, and callbacks.
- [API errors](docs/api-errors.md): nested server diagnostics, effective error
  messages, and source-compatibility guidance.
- [Card protocol alignment](docs/card-protocol.md): source hierarchy and
  verification workflow for Card JSON and card callbacks.
- [Events, WebSockets, and channels](docs/events-and-channels.md): webhook
  dispatch, long connections, trusted user channels, replies, and updates.
- [OAuth SSO](docs/oauth-sso.md): Feishu and Lark browser login, PKCE, Bearer and
  DPoP device authorization, token refresh, and application-owned sessions.
- [Marketplace ClientAssertion](docs/marketplace-client-assertion.md):
  app-secret-free tenant-token exchange with caller-owned signing.
- [DPoP](docs/dpop.md): opt-in proof modes, token bindings, key stores,
  registration polling, rotation, and bounded clock correction.
- [VC meeting bots](docs/vc-bots.md): event queries, joining and leaving meetings,
  messages, countdowns, active meetings, invitations and ending a meeting as host.
- [Spark app export](docs/spark-app-export.md): streaming source archives,
  storage files, quotas, and app release lifecycle operations.
- [Spark apps](docs/spark-apps.md): server-side owner and app filters,
  deletion, runtime logs and traces, [automation triggers](docs/spark-apps.md#manage-automation-triggers),
  [OpenAPI key management](docs/spark-apps.md#manage-openapi-keys),
  collaborator policy and Lark app bindings.
- [Spark cloud sessions](docs/spark-sessions.md): user-token session creation,
  queue-aware status reads, chat cancellation, and paginated replies.
- [Spark database migration](docs/spark-db-migration.md): explicit preview,
  irreversible apply, and caller-owned asynchronous status polling.
- [Mail user-mailbox threads](docs/mail-v1-threads.md): conversation reads
  and batch label, folder, and Trash operations.
- [Drive token lookup](docs/drive-token-lookup.md): underlying object metadata
  resolution without implicit download or export.
- [Unified KMS](docs/unified-kms.md): tenant-scoped autonomous-key lifecycle,
  deletion plans, recovery, and import material.
- [Base v3 application mode](docs/base-v3-apps.md): user-token workspace,
  BaseApp, page, and block operations.
- [Base v3 dashboards](docs/base-v3-dashboards.md): dashboard and dashboard
  block lifecycle, chart data, and layout operations.
- [Base v3 sharing](docs/base-v3-sharing.md): dashboard and form sharing
  reads and partial updates with user or tenant credentials.
- [Base v3 forms](docs/base-v3-forms.md): form lifecycle and form-question
  operations, including explicit destructive-delete semantics.
- [Base v3 workflows](docs/base-v3-workflows.md): workflow lifecycle with
  caller-owned definition bodies.
- [Base visible fields](docs/base-visible-fields.md): full-list view and form
  field visibility and ordering.
- [Base v3 field extensions and record share links](docs/base-v3-field-extensions.md):
  typed extension configuration, cell updates, and batch record links.
- [Docs AI document content](docs/docs-ai.md): modern Docx content fetches,
  updates, asynchronous-task reads, and version-history operations.
- [Slides AI presentation content](docs/slides-ai.md): XML presentation and
  slide operations with version-history support.
- [Documentation index](docs/README.md): detailed guides and runnable examples.

## Migration from 0.4

Use a typed destination and content with `client.im().message.send`. A
successful call returns a checked message ID. If a write fails, check
`error.submission_state()` before deciding whether to retry. `max_attempts`
includes the first attempt. Move optional long-message workflows to
`messaging` and use `channel` for inbound admission and deduplication.

The [migration guide](docs/migration-0.5.md) walks through replying to a
quoted message, moving off the removed wrappers and updating stored data.

## Migration from 0.3

Update the dependency to `0.4.0` and retain the features you use. Run
`cargo check --all-targets` in your application to find affected call sites.

- Import `larksuite_oapi_sdk_rs::LarkError` instead of
  `larksuite_oapi_sdk_rs::service::drive::LarkError`. Import
  `ERR_CODE_DEVICE_AUTHORIZATION_PENDING` from
  `larksuite_oapi_sdk_rs::constants` instead of `service::authen`.
- Update exhaustive error matches and request literals using the
  [upgrade notes](CHANGELOG.md#upgrading-from-0314). Get service handles
  from `client.admin()`, `client.corehr_v2()` and `client.mail()`.
- Check application retry loops. A write can succeed even if the response
  times out. See [request timeouts](docs/api-errors.md#request-timeouts)
  and the [typed operation index](docs/typed-service-operations.md) for
  credential requirements and retry behavior.

## Migration from 0.2

Version 0.3 makes API-breaking corrections so the public Rust surface matches
the upstream Lark contracts more closely.

- Replace `Client` with `LarkClient` and `ClientBuilder` with
  `LarkClientBuilder`.
- Replace `client.wiki()` with `client.wiki_v1()` or `client.wiki_v2()`.
- Replace `do_req`, `do_req_typed`, and verb helpers with `raw_request*` and an
  `ApiReq` when a dedicated typed resource is unavailable.
- Treat Hire v1 `IdNameObject.name` as `Option<I18n>` with `zh_cn` and `en_us`
  fields.
- Handle JSON construction failures as `LarkError::Json`; legacy card element
  helpers are fallible for the same reason.
- Use `JsonValue` for intentionally dynamic API data instead of public
  `serde_json::Value` model fields.

Typed REST responses and incoming event payloads are `#[non_exhaustive]`.
Deserialize them and read their public fields as before, but do not use struct
literals to create server-owned values.

## Cargo Features

| Feature | Description |
| --- | --- |
| Default | HTTP event dispatch, card callbacks, IM sending, editing, attachment transfers and content decoding. |
| `ws` | WebSocket long-connection event client with protobuf framing built in Rust. |
| `messaging` | Ordered text and Markdown delivery, coalesced edits, IM file and URL sources, playback duration inference and [CardKit delivery and snapshot buffering](docs/cards.md#deliver-and-finish-a-streaming-card) without WebSocket dependencies. |
| `channel` | Tenant-scoped bot identity, admission, deduplication and event observers. Enables `messaging` and `ws`. |
| `axum` | Axum adapters for webhook and card-action handlers. |

Cargo unifies enabled features across the dependency graph. Enabling `channel`
therefore enables both `messaging` and `ws`; enabling `messaging` and `ws`
separately does not enable the `channel` runtime API.

```toml
[dependencies]
larksuite-oapi-sdk-rs = { version = "0.5.0", features = ["ws", "axum"] }
```

## API Coverage

The SDK provides dedicated resources across IM, Calendar, Drive, Docs, Sheets,
Bitable, Contacts, Approval, VC, Wiki, Hire, and the broader Lark/Feishu
OpenAPI surface. Generated smoke tests verify request paths, query inputs,
bodies, uploads, downloads, and response handling. See the
[changelog](CHANGELOG.md) for release detail and the
[examples index](examples/README.md) for runnable calls.

## Requirements

- Rust 1.95.0 or newer
- Rust edition 2024

## Contributing

See the [contributing guide](CONTRIBUTING.md) for
[Rust coding standards](contributing/rust-coding-standards.md), testing
conventions, and pre-pull-request verification commands.

## License

Licensed under [MIT](LICENSE).
