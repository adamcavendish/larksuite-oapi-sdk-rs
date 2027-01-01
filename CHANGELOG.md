# Changelog

## [0.5.0]

### Upgrading from 0.4.0

Set `larksuite-oapi-sdk-rs = "0.5.0"` and keep Rust 1.95.0 or later.
This release changes public Rust APIs and some delivery defaults. The
[migration guide](https://github.com/adamcavendish/larksuite-oapi-sdk-rs/blob/0.5.0/docs/migration-0.5.md)
maps the removed methods, request bodies, response fields and feature flags
to their replacements.

### Sending and reading messages

- Parse separate message, chat, thread, user, file, card and document IDs.
  Use `UserIdentity` for the aggregate incoming user fields. Docx raw
  content now returns text directly and distinguishes missing from empty.
- Replace `SendInput` and string-based IM create and reply bodies with
  `SendMessage`. A successful send returns a checked `MessageReceipt`.
  A failed reply stays on its original route. Edits, recalls, reactions
  and merged forwards retain their own response contracts.
- Upload an attachment explicitly and keep its typed key for later sends.
  Complete downloads expose the content type, an independent resume
  limit and bounded collection. Use `messaging` for file and URL sources.
- Decode incoming events, history and forwarded messages through the
  same interface. Read localized posts and nested cards, keep the original
  embedded content and verify the message and scope before using a quote.
- Use `messaging::LongMessage` to plan UTF-8 and JSON byte limits, keep
  part keys and resume after a partial delivery. Markdown posts and plain
  text are separate choices.

### Cards and events

- Validate Card JSON 1.0 and 2.0 documents before sending. Reuse a checked
  2.0 document with CardKit. Encode button actions with application types,
  decode form values independently and return a checked toast or card.
- Prepare and persist CardKit updates before submission. Text and document
  updates share a sequence. With `messaging`, save a delivery and buffer
  complete snapshots through the final streaming-mode change.
- Keep single IM operations and callbacks available with default features
  or `ws` alone. Use `channel` for inbound admission, shared observers and
  tenant-scoped bot identity and deduplication. Register one card responder.
  Store an application record for queued work. Channel events and their
  card actions no longer implement Serde.

### Request behavior and diagnostics

- Rename `max_retries` to `max_attempts`. The first request counts, the
  default is two and zero fails client construction. Use one to turn off
  retries. IM delivery requires a valid key for replay. IM uploads and
  CardKit writes make at most one attempt.
- Inspect `LarkError::submission_state` before repeating a write. A missing
  receipt or a lost response needs reconciliation. Use the SDK's status,
  code, log ID and cause accessors in place of dependency error matching.
- Leave `file_download` off for service methods using the shared REST
  JSON decoder and for the Go bridge. These calls now reject the option
  to prevent silent success on a platform error. Use dedicated download
  methods for files.
- Writes returning `EmptyResp` or `EmptyRespV2` accept zero-byte 2xx
  responses. Base role deletion and the advanced permission switch still
  check nested business errors when a response body is present.
- Inspect application scope grants by tenant or user identity. Missing
  data and unknown grant states remain distinguishable from denial.
- Keep credentials and raw request, response and webhook data out of
  wrapper `Debug` output. Direct field access and serialization still
  expose the original values.

## [0.4.0] - 2026-12-31

### Upgrading from 0.3.14

Set `larksuite-oapi-sdk-rs = "0.4.0"` in Cargo.toml and keep your existing
feature flags. The minimum Rust version remains 1.95.0.

- Import `LarkError` from the crate root. Replace the former
  `service::authen::ERR_CODE_DEVICE_AUTHORIZATION_PENDING` import with
  `constants::ERR_CODE_DEVICE_AUTHORIZATION_PENDING`.
- Update exhaustive matches on `LarkError` for `Agent`,
  `MessageResourceDownload`, `MailAttachmentDownload`, `MailBodyDecode`,
  `InvalidMinuteStatistics`, `MissingPageToken`, `RepeatedPageToken` and
  `RegistrationFailed`. Propagate errors your application does not handle.
- Obtain service handles through `client.admin()`, `client.corehr_v2()` and
  `client.mail()` if you previously constructed those version structs by hand.
- For exhaustive request literals, add the optional fields below or use
  `..Default::default()` to omit them. Use `..` in patterns that ignore them.

| Request type | New field |
| --- | --- |
| `service::search::v2::DocFilter` | `secure_label_ids` |
| `service::contact::v3::DeleteUserReqBody` | `agent_employee_acceptor_user_id` |
| `service::mail::v1::SendUserMailboxMessageReqBody` | `headers` |

### Request behavior

- Explicit app and tenant tokens take precedence over cached credentials.
  For eligible requests, the SDK can replace a rejected managed token once
  within the configured attempt limit. Callers handle their own token failures.
- The per-attempt timeout now includes reading buffered response bodies.
  Page iterators report missing or repeated continuation tokens.
- IM forwards without a nonblank UUID, IM uploads and Mail sends make one
  attempt. Check the outcome before resubmitting a timed-out write.
- Use a user token for Mail's `me` alias. Give a mailbox address when using
  a tenant token. Spark storage downloads require a user token and a file key
  or URL. HTTP and JSON platform errors are reported as download failures.
- Whiteboard batch deletion sends DELETE with a JSON body and returns the
  previous revision.

### Services

- Added 95 typed methods and updated two existing operations. The
  [typed service index](https://github.com/adamcavendish/larksuite-oapi-sdk-rs/blob/0.4.0/docs/typed-service-operations.md)
  lists all 97 routes and their accepted credentials. Raw and Go compatibility
  calls remain available and share the same redaction and retry rules on
  these routes.
- Added streaming conversations for Agent and Coworker, plus Agent file
  uploads, session management and conversation history.
- Added Base v3 schema, record, table, view, permission and attachment
  operations. Drive now supports file history, version downloads, access
  requests and secure labels. Wiki supports moving nodes to Drive.
- Added Calendar availability checks, agenda and recurrence reads, attendee
  management and invitation results. Added VC meeting search, notes and
  transcripts, plus Minutes search, media generation, clips and transcript edits.
- Added IM search, batch reads, resumable attachment downloads and bot menus.
  Mail now supports drafts, recall, delivery checks, attachment downloads,
  sender lists and automatic replies.
- Added Spark runtime metrics, logs and traces, analytics, database import
  and export, environment variables, roles, automation triggers and API keys.
- Added user approval actions, task search, CoreHR onboarding and severance
  workflows and tenant AI usage logs. Preserved additional model fields
  including approval comment cursors and synchronized IM message links.

### Authentication and event delivery

- Added Accounts Bearer device login and token refresh. Registration now
  enforces polling deadlines and reports denials and expired requests.
- Added WebSocket discovery with tenant tokens, including DPoP-bound tokens.
  Permanent handshake rejections stop reconnect attempts.
- Isolated webhook and WebSocket callback panics, added raw card responses
  and delayed channel deduplication completion until the handler succeeds.

## [0.3.14] - 2026-12-05

### Upgrade notes

- Spark `get_release` now returns `GetAppReleaseResp` with
  `Option<AppReleaseDetail>` data. Read typed fields such as `detail.status`
  and `detail.current_node_info`. The original JSON remains available through
  `response.api_resp.raw_body`.
- Update exhaustive OKR v2 request struct literals for the new
  `apply_to_draft` field. Set it to `None` to omit the field, or use
  `..Default::default()` when constructing requests.

### REST service coverage

- Added Spark app list filters, deletion, and business feature operations
  with caller-supplied idempotency keys for feature enable requests.
- Added Spark app source tree listing and raw source-file streaming, plus
  database audit settings and paginated row-change events.
- Added Spark OpenAPI key metadata, collaborator and policy reads, and Lark app
  binding APIs, including bind and unbind in the development environment.
- Corrected Spark app release routes to use `/v1` and added server-side
  status filtering and typed approval details.
- Added OKR v2 draft markers and draft-aware reads, lists, iterators, and
  writes, including objective draft publication and discard.

### Authentication

- Added marketplace tenant-token exchange using caller-supplied JWT client
  assertions and a tenant key. Client-assertion tenant-token exchanges also
  support an explicit OAuth audience.
- Added DPoP-bound device authorization and user-token refresh, including
  Accounts clock calibration and bounded clock-skew recovery.

### Events and WebSocket

- Preserved both Drive comment notice layouts and added accessors for the
  effective document identifiers and mention flag.
- Removed the `protoc` build requirement for `ws` and `channel`. WebSocket
  framing uses Rust `prost` types with the existing wire format.

### Request and response handling

- Prevented automatic replay of IM sends and replies without a nonblank UUID
  and of single-attempt Spark writes, including release creation. IM calls
  with a supplied UUID retain configured retries.
- Preserved platform error codes and log IDs when error data differs from the
  success response type. Non-success HTTP responses without a usable platform
  error retain their HTTP status.

### Documentation and validation

- Documented stopping the background token-cache cleanup with
  `JoinHandle::abort()` and added coverage for periodic expiration.
- Compiled API error, Spark, and event guide snippets as doctests and removed
  duplicate suites from CI.

## [0.3.13] - 2026-10-29

### REST service coverage

- Added Spark app storage file listing, metadata, signed downloads, quota,
  presigned uploads, upload callbacks, and batch removal operations.
- Added Spark database usage and quota queries with explicit environment
  selection, plus dev-to-online schema migration preview, apply, and status.
- Added Spark app release creation, status, and pagination APIs.
- Added Spark cloud session creation, listing, status, chat, stop, and paginated
  message reads with queue-aware, caller-owned polling guidance.
- Accepted documented binary Content-Type aliases for Spark source exports
  while retaining bounded handling for HTTP 200 JSON and text errors.

### Authentication and transport

- Added opt-in DPoP proofs for app registration polling, OAuth token issuance,
  and resource requests, including token-bound cache/retry propagation,
  configurable key stores, key rotation, and bounded clock correction.
- Added trusted platform URL routing for API, OAuth, registration, streaming,
  and WebSocket bootstrap requests while preserving external and presigned
  destinations.
- Enabled `HTTP_PROXY`, `HTTPS_PROXY`, and `NO_PROXY` handling for SDK and
  standalone registration clients.
- Rejected nonzero OAuth token responses before caching client-assertion tenant
  tokens and exposed fresh issuance `status_message` advisories.

### Events and WebSocket

- Enforced configured webhook verification tokens and added per-request
  credential-provider snapshots for rotation without rebuilding handlers.
- Added WebSocket connection-host overrides and dedicated handshake headers
  that persist across reconnects while preserving the existing connector API.

### Compatibility and diagnostics

- Preserved server-rendered `error.message` in `CodeErrorInfo` and API error
  display, with fallback to the existing top-level `msg` value.
- Restored DPoP bindings from compatible key stores and safely reissued stale,
  malformed, or mismatched cached records.
- Refreshed Card protocol CLI provenance and the checked-in parity metadata.

### Documentation

- Added API-error, DPoP, Spark storage/quota/migration/release/session, and
  gateway guidance, along with runnable examples for DPoP key stores and
  routing.
- Clarified VC event-reading behavior and caller-owned retry, upload, polling,
  and irreversible-operation boundaries.

## [0.3.12] - 2026-09-12

### REST service coverage

- Added Spark app source export by app ID or share token, with streaming
  archive responses and bounded handling of HTTP 200 JSON/text errors.
- Added VC meeting-bot event queries, join, leave, message, active-meeting,
  and countdown operations; meeting search now supports user and tenant tokens.
- Added tenant-scoped Unified KMS autonomous-key lifecycle, deletion plans,
  recovery, and import-material operations.
- Added Base v3 dashboards and dashboard blocks, chart data and layout
  operations, forms and questions, workflow lifecycle, and ordered view/form
  visible-field reads and updates.
- Added Mail user-mailbox thread reads and batch label, folder, and Trash
  operations with user or tenant credentials.
- Added Docs AI asynchronous-task reads, Wiki node lookup by token, and
  Drive v2 object metadata lookup by token.
- Added an opt-in Slides AI XML-lint request-body wrapper without changing
  existing generic write defaults.

### Reliability and compatibility

- Fixed silent-peer and ping-write WebSocket failures so stalled sessions
  enter the existing reconnect lifecycle.
- Isolated app and tenant token cache entries by an app-secret fingerprint
  so secret rotation cannot reuse another credential's cached token.
- Preserved VC countdown items, magic-share start reasons, and structured
  user IDs while retaining legacy string-ID access.
- Aligned Go service/event metadata and card protocol reference revisions
  with Go SDK v3.12.0.

### Documentation

- Added guides and request-contract tests for the new service workflows,
  including export error handling, form deletion semantics, and caller-owned
  orchestration and retry boundaries.

## [0.3.11] - 2026-08-29

### Channel

- Added cancellable WebSocket shutdown, bounded writes, finite bootstrap
  reconnect handling, and injectable gateway dialers for controlled
  integrations.

### REST service coverage

- Added typed Base v3 field-extension settings and cell updates, partial batch
  record-share links, and Calendar event joins with opaque share tokens.

### Documentation

- Added a queue-backed WebSocket bot tutorial and example with typed event
  dispatch, lifecycle health signals, idempotent replies, and troubleshooting.
- Expanded Lark and Feishu discoverability guidance and contributor-facing
  community, conduct, and security documentation.

## [0.3.10] - 2026-08-28

### Cards

- Added stable Card JSON 2.0 validation codes, structured diagnostics, and
  concrete JSON Pointer paths for invalid authoring input.
- Added checked constructors for automatic, fixed, and weighted column layouts,
  plus documented margin, padding, and spacing values.

### Compatibility

- Card JSON 2.0 remains strictly validated by `CardDocument`; CardKit continues
  to be a separate API surface.

## [0.3.9] - 2026-08-27

### Cards

- Fixed CardKit full, batch, settings, and element mutations to decode the
  documented empty `data: {}` response object.

## [0.3.8] - 2026-08-26

### Cards

- Added a typed CardKit card-entity IM envelope so a created CardKit entity can
  be sent as an interactive message before it receives updates.

### REST service coverage

- Added Drive v1 media preview downloads with typed preview parameters and
  binary response handling.

## [0.3.7] - 2026-08-26

### Cards

- Added validated, versioned Card JSON 1.0 and 2.0 models with complete
  documented handwritten components, callback behavior, exact protocol
  fixtures, and shared Go/CLI reference alignment.
- Added CardKit document creation, ordered content streaming, settings and
  element mutations, batch actions, and template-instance variable updates.
- Added published Card Builder template delivery through typed
  `TemplateMessage<T>` bindings, while retaining `JsonValue` for dynamic
  template variables.
- Deprecated the historical incomplete `card::Card` facade in favor of the
  versioned Card JSON roots.

### Compatibility

- Interactive-message create, reply, update, patch, and channel edit helpers
  now require a validated Card JSON document or Card Builder template message;
  arbitrary serializable values can no longer bypass card validation.

### REST service coverage

- Added Calendar v4 event-organizer transfer with user or tenant credentials.
- Added Base template-center operations and IM read-status inputs aligned with
  the Go v3.10.0 SDK, including refreshed VC bot event detail coverage.

### Tooling

- Added deterministic embedded-card protocol inventories and fixtures to the
  aggregate reference-alignment gate, covering Card JSON, CardKit, and
  published Card Builder template delivery.

## [0.3.6] - 2026-08-21

### Authentication

- Added Feishu and Lark OAuth SSO support, including authorization-code and
  PKCE exchange, refresh-token rotation, device authorization, and token
  revocation.
- Retried pending Feishu device authorization responses at the server-provided
  polling interval.

### REST service coverage

- Added user-token Spark v1 Base-to-database sync operations.
- Added Base v3 record reads; user-token workspace, BaseApp, page, and block
  operations; and dashboard and form sharing reads and partial updates. Share
  updates preserve explicit `false` settings and accept user or tenant tokens.
- Added Docs AI v1 document content and history operations.
- Added Slides AI v1 presentation, slide, history, and image-rendering
  operations, including Base64 image decoding helpers.

### Channel

- Added the `messaging` feature and `LarkClient::channel_messaging()` for
  high-level outbound messaging without WebSocket dependencies. The `channel`
  feature continues to enable the complete messaging and WebSocket runtime.
- Deprecated outbound methods on `Channel`; their behavior remains available
  through `ChannelMessaging`.

### CI

- Parallelized pull-request validation while retaining test, coverage, MSRV,
  package dry-run, and quick-check evidence.

## [0.3.5] - 2026-08-09

### REST service coverage

- Added typed Bot v4 search and OKR v2 resources, including token-aware
  pagination, wire-contract coverage, and runnable examples.

### Events

- Added typed Go v3.9.10 Approval and VC webhook handlers, including approval
  instance/task status changes and VC note generation.

### WebSocket

- Fixed long-connection callback ACKs to preserve successful typed callback
  responses, including card-action toasts and replacement-card data.

### Tooling

- Added deterministic Go P1/P2 typed webhook parity verification to prevent
  missing typed event routes.

## [0.3.4] - 2026-07-31

### Channel

- Added strict `Channel::reply` and `Channel::reply_in_thread` helpers that
  never fall back to a top-level send. High-level channel sends now accept
  Lark idempotency UUIDs and derive unique UUIDs for split messages.

### Compatibility

- Renamed the version-bound `GoV397*` compatibility bridge to
  `GoCompatibility*` and `go_compatibility()`. The prior type names, module
  path, and accessors remain available as deprecated aliases.

## [0.3.3] - 2026-07-29

### Application

- Fixed Application v7 slash-command create and update requests to send icons
  at the API-required top level instead of under `description`.

## [0.3.2] - 2026-07-29

### Application

- Added typed Application v7 slash-command create, list, update, and delete
  resources with tenant-token transport and typed descriptions, locale maps,
  and icons.

## [0.3.1] - 2026-07-24

### Channel

- Fixed rich-post receive-event normalization when `title`, `content`, and
  `content_v2` are placed at the root instead of under a locale. Root-level
  images are now exposed as channel resources, and matching `content` and
  `content_v2` images are emitted once.

## [0.3.0] - 2026-07-23

### Breaking changes

- Removed the redundant `LarkClient::{do_req, do_req_typed, get, post, put,
  patch, delete}` methods. Use the explicit `raw_request*` APIs with an
  `ApiReq` instead.
- Renamed the public `Client` and `ClientBuilder` types to `LarkClient` and
  `LarkClientBuilder`. The legacy names are not retained as aliases.
- Removed the ambiguous `LarkClient::wiki()` compatibility accessor; use
  `wiki_v1()` or `wiki_v2()` explicitly.
- Updated Hire v1 `IdNameObject.name` to the typed `I18n` API shape and removed
  its non-Go `zh_name` and `en_name` fields.
- Made legacy `MessageCard::element` and `MessageCardAction::action` fallible.
  They now return `LarkError::Json` instead of silently inserting JSON `null`
  for invalid generic elements. Public JSON construction helpers now return
  `LarkError::Json` rather than exposing `serde_json::Error` directly.
- Marked server-owned typed REST responses, response wrappers, event envelopes,
  and event payloads `#[non_exhaustive]`. Downstream code can continue to
  deserialize and read their fields, but must not construct them with struct
  literals. Caller-owned request, transport-input, callback-reply, and
  domain-error types remain directly constructible.
- Replaced public `serde_json::Value` model fields, request helpers, event
  payloads, and card payloads with the SDK-owned `JsonValue` wrapper. Use
  `JsonValue` for intentionally dynamic API data.

### Client

- Removed Marketplace app-ticket background work from synchronous client
  construction. Marketplace clients now build outside Tokio; tickets remain
  available through lazy acquisition or explicit `resend_app_ticket` calls.

### Tooling

- Added a reproducible Go `v3.9.9` service contract catalog for future
  resource-generation work. It records 1,562 request definitions without
  changing runtime dispatch or generated Rust resource implementations.
- Added a deterministic Go-to-Rust request parity report. It distinguishes
  typed and GoV397 bridge coverage from metadata mismatches, missing contracts,
  and unsupported request templates that need explicit extractor support.
- Extended the parity extractor to cover CoreHR, Performance, and Hire local
  request macros. The v3.9.9 baseline now resolves all 1,562 Go request
  contracts without missing, mismatched, or unresolved entries.
- Added CI enforcement for GoV397 metadata, the Go service catalog, and the
  Go-to-Rust parity report against the pinned Go v3.9.9 reference.

### WebSocket

- Added branch-parity trusted user channels with channel tags, gateway query
  parameters, connection controls, and explicit user attach/detach operations.

### REST service coverage

- Aligned the implemented Go service request contracts for multipart uploads
  and tenant/user token capabilities. Document AI and upload resources now use
  `FormDataField` bodies instead of JSON placeholders; the parity baseline has
  no remaining request metadata mismatches.
- Replaced public `serde_json::Value` fields, query bodies, request helpers,
  event and card payloads with the SDK-owned `JsonValue` wrapper. Closed API
  contracts remain Go-shaped models; intentionally dynamic JSON now has a
  stable SDK type.
- Replaced every remaining direct raw JSON REST request-body parameter with a
  serializable input across the service clients. Explicit query and iterator
  transport state continues to retain JSON values where requests must be
  replayable or API shapes are genuinely dynamic.
- Replaced the remaining raw Hire v1 request-body parameters with serializable
  typed inputs. Paginated Hire searches now use a replayable request-body
  wrapper, preserving safe multi-page request behavior.
- Replaced raw Hire v1 job-open and talent folder, identity-lookup, onboarding,
  and tagging mutation payloads with Go-shaped request models.
- Replaced raw CoreHR v1, VC v1, Docx v1, and OKR v1 JSON mutation payloads
  with Go-shaped request models. CoreHR now covers organization, metadata,
  offboarding, leave, calendar, and security-group writes; VC covers room,
  meeting, export, recording, reservation, and hierarchy writes.
- Replaced raw Task v2, Directory v1, Application v6, IM v2, and CardKit v1
  mutation bodies with Go-shaped request models, including task collaboration,
  directory employee lifecycle, application configuration, feed-card, tag,
  and card-element operations.
- Added typed Sheets v3 range-value, rich-text cell, find/replace, dimension,
  filter, sheet-property, and dropdown-option payloads. Range responses now
  expose structured range and update metadata instead of raw JSON.
- Replaced Go-backed raw CoreHR v1 and Lingo v1 request and response fields
  with concrete contact, hierarchy, permission, metadata, classification,
  image, status, and search-filter models.
- Replaced Go-backed raw Aily, Helpdesk, and Hire v1 request and response
  fields with concrete session, knowledge, ticket, notification, offer, and
  recruitment-configuration models.
- Replaced concrete Approval v4, Attendance v1, and Search v2 shared and
  response payload fields with Go-shaped models for attachments, i18n,
  approval actions, attendance rules, search schemas, filters, and results.
- Added typed Document AI recognition result graphs for invoice, identity,
  travel permit, license, resume, and contract field-extraction responses.
- Replaced raw Docx document and shared block fields with the existing
  Go-shaped document, text, table, media, task, and embedded-content models.
- Replaced nested JSON response fields across CoreHR, Attendance, VC, Mail,
  Application, Directory, Performance, Payroll, Docx, Approval, and related
  services with Go-shaped model graphs. Response data now reserves raw JSON
  only for Go-defined open-ended values.
- Replaced the remaining raw V2 response payloads across Performance, Approval,
  Directory, Payroll, Docx, Cardkit, OKR, Lingo, Baike, Application, Trust
  Party, Admin, ACS, and Bitable with Go-shaped response-data wrappers or
  code-only responses. No raw `impl_resp_v2!` response aliases remain.
- Added Go-shaped legacy response payloads for Sheets find/replace, Helpdesk
  agent schedules, Task batch deletes, Docx raw content, and Drive Explorer
  file creation. Status-only Auth, Board, Calendar, Directory, and OKR
  responses now discard their data bodies explicitly.
- Replaced Board v1 raw node and theme payloads with the complete Go-shaped
  whiteboard model graph, including typed node creation and PlantUML requests.

- Replaced raw response payloads across CoreHR v1 and v2, APaaS, VC,
  Attendance, Mail, Application v6, and Compensation v1 with Go-shaped
  response-data wrappers or code-only responses where the Go SDK has no data.
- Added typed CoreHR v1 reference and job-taxonomy responses for country
  regions, currencies, national ID types, subdivisions, subregions, transfer
  reasons and types, employee types, jobs, job data, and job families.
- Added typed CoreHR v2 recent-change responses for company, cost center,
  custom organization, department, job, job family, job grade, job level,
  location, and position resources.
- Corrected CoreHR v1 and v2 status-only response wrappers so they expose unit
  data rather than untyped JSON payloads.
- Added typed CoreHR v1 common-data identifier conversion and enum-option
  metadata responses.
- Added typed CoreHR v1 company, department, job-level, location, and
  working-hours write responses, plus working-hours reads.
- Added typed Hire v2 interview-record and composite-talent response graphs,
  including nested assessment, custom-data, attachment, talent-pool, tag, and
  I18n models.
- Added Go-shaped typed Task v2 task, attachment, comment, custom-field,
  section, tasklist, and activity-subscription responses.
- Added typed Base v2 role, Block v2 entity/message, Security & Compliance v2
  device-record, MDM v3 country-region, and IM v2 feed-card/tag responses.

### Internal maintenance

- Split `LarkClient` implementation into focused builder, service-accessor,
  raw-request, and token modules without changing its public API.
- Shared identical Hire v1 and v2 I18n, identifier/name, registration, and
  resume-source models while preserving their versioned public paths.
- Routed JSON response creation through the common v2 response conversion
  path.

## [0.2.2] - 2026-07-11

### REST service coverage

- Added typed Hire v1 Offer salary-plan and job-requirement custom-data
  response leaves.
- Added typed Hire v1 Job response data for job configuration reads and writes,
  plus combined job create and update helpers.
- Added a typed Hire v1 application Offer response with structured offer,
  compensation, and send-record data.
- Added a typed Hire v1 Job detail response with structured job, manager,
  requirement, address, configuration, tag, and stage-count data.
- Added typed Hire v1 application-detail summaries and code-only application
  and Job lifecycle action responses.
- Added code-only response wrappers for selected Hire v1 talent, job
  requirement, agreement, advertisement, agency, EHR import, and Offer-field
  mutation helpers.
- Completed Go-backed code-only response wrappers across Hire v1 ECO account,
  background-check, package, exam, and exam-paper mutation helpers.
- Completed typed Hire v1 application-detail response branches for evaluations,
  interviews, Offer, employee, agency, portal, and referral data, plus intern
  Offer-status responses.
- Completed typed Hire v1 application-detail interview assessment, referral
  relationship, and application Offer delivery and address leaf models.
- Added typed Hire v1 interview feedback-form configuration and round-type
  assessment-template response models.
- Added typed Hire v1 background-check order reports, progress, contacts,
  provider, custom-field, and investigation-item response models.
- Added typed Hire v1 role permission scopes and reusable schema, questionnaire,
  and Offer-schema detail response models.
- Added typed Hire v1 job custom-field values, storefronts, stage counts,
  job-requirement custom fields, and Offer application-form configuration.
- Added typed Hire v1 Talent profile custom data, registrations, interview
  summaries, and interview-record scoring and assessment responses.

### App registration

- Added `AppAddons.preset` support, including explicit empty add-ons when the
  preset is disabled.

### Documentation and maintenance

- Reworked the README around installation, quick starts, common flows, feature
  flags, API coverage, and runnable examples.

## [0.2.1] - 2026-07-09

### REST service coverage

- Added lazy pagination iterators for generated Contact and Bitable list/search
  resources, with shared `limit`, `page_token`, and `next_page_token` controls
  matching the existing IM, Drive, and CoreHR iterator behavior.
- Added typed Hire v1 catalog responses and lazy iterators for registration
  schemas, resume sources, job functions, job types, locations, roles, and
  websites.
- Added typed Hire v1 reference responses for subjects, talent folders,
  termination reasons, todos, and user-role assignments, with lazy iterators
  for the paginated reference lists that expose Go SDK iterator support.
- Added typed Hire v1 task list responses and lazy iterators for evaluation,
  exam-marking, and interview tasks.
- Added typed Hire v1 interview-support list responses for application
  interviews, interviewers, feedback forms, registration schemas, and round
  types, with lazy iterators where the Go SDK exposes iterator support.
- Added typed Hire v1 website posting responses for website job posts, referral
  job posts, portal apply schemas, and website channels, with lazy iterators
  for the paginated job-posting and portal schema surfaces.
- Added typed Hire v1 read/list responses for job process and schema config,
  Offer application forms and approval templates, questionnaires, talent tags,
  employees, evaluations, notes, interview records, tripartite agreements, and
  background check orders, with lazy iterators where the Go SDK exposes
  `ListByIterator`.
- Added typed Hire v1 referral and talent read/search responses for referral
  lookup/search, talent object schemas, talent operation logs, and talent
  pools, with a lazy iterator for talent pool search.
- Added typed Hire v1 external read responses for external applications,
  external background checks, external interviews, external offers, and
  talent interview lookups, with lazy iterators for the Go-backed external
  list and batch-query surfaces.
- Added typed Hire v1 job utility read/search responses for job publish
  record search, job requirement lookup by ID, and location query helpers.
- Added typed Hire v1 agency read/query responses for agency batch query,
  agency detail, account lookup, protection search, and agency query helpers.
- Added typed Hire v1 auxiliary read responses for diversity inclusion search,
  interview record attachments, interview minutes, and website delivery task
  lookups.
- Added typed Hire v1 utility responses for job managers, referral account
  assets, talent ID lookup, test search, and website delivery creation, with a
  lazy iterator for test search.
- Added typed Hire v1 write utility responses for employee, interviewer, note,
  attachment, and website channel write helpers.
- Added typed Hire v1 external and adjacent write responses for external
  application, background check, interview, offer, interview assessment,
  referral reward, talent external info, and website site-user helpers.
- Added typed Hire v1 existing-model write responses for job manager batch
  updates, job requirement creation, referral account write actions, referral
  account reconciliation, referral account withdrawals, and tripartite
  agreement creation.
- Added typed Hire v1 simple Talent and Exam write responses for folder
  updates, combined talent create/update, talent-pool moves, and exam creation.
- Added typed Hire v1 action response wrappers for application transfer-onboard
  and job recruiter lookups.

### Documentation and maintenance

- Added an IM streaming-download example that writes chunks to disk, computes
  SHA-256 incrementally, and supports an optional byte limit.

## [0.2.0] - 2026-07-03

### REST service coverage

- Added named query-input structs and `*_by_query` methods across the generated
  service surface, including ACS, Admin, Application, Approval, Attendance,
  Auth/Authen, Baike, Bitable, Calendar, Contact, CoreHR, Directory, Docx,
  Drive, Helpdesk, Hire, IM, Lingo, Mail, Search, Task, VC, and related
  modules.
- Preserved existing positional methods as compatibility adapters while routing
  request construction through shared `RestRequest`, `PageQuery`, JSON,
  download, and upload helpers.
- Added a Go SDK v3.9.7 parity endpoint surface through `client.go_v397()` for
  generated endpoints that are not yet promoted to dedicated Rust resources.
- Added typed resources for bridge groups and expanded generated-service smoke
  coverage for request paths, query parameters, bodies, downloads, and uploads.

### Channel and event handling

- Added channel parity helpers for Go-SDK-style message normalization, send
  flows, upload inputs, runtime policy checks, bot identity caching, and stream
  handling behind the `channel` feature.
- Hardened typed callback decoding before handler dispatch and split callback
  payload, response, card action, and dispatch code into smaller internal
  modules.
- Added typed auth, e-learning, and task event coverage and shared card locale
  generation through the existing macro infrastructure.

### Documentation and maintenance

- Added curated runnable examples for OAuth, generated service calls, IM
  messaging, uploads/downloads, WebSocket events, channel helpers, and Go parity
  endpoints.
- Split the generated smoke-test harness into service-area modules while
  keeping the same request-shape coverage.
- Removed the standalone IM topic and card migration note now that the README
  and typed examples cover the supported channel and IM paths.

## [0.1.2] - 2026-06-15

### Event parity

- Replaced raw or stale P2 event payload shapes with typed structs for the
  security and compliance, compensation, apaas, moments, and helpdesk modules.
- Typed the IM message sender and mentions fields, removing the raw
  `serde_json::Value` shapes in favor of `UserId` and `Mention`.
- Removed stale raw event handler registrations that no longer matched the Go
  SDK event keys.
- Removed unsupported raw event modules and placeholder event modules without
  Go-backed payloads.
- Reduced typed event boilerplate with a shared `event_handlers!` macro and a
  common `events::common` module for shared payload types.

### Internal

- Added a `service_accessor!` macro to generate the `Client` service accessors,
  collapsing the repeated accessor boilerplate.
- Routed `EventDispatcher` and `CardActionHandler` through a shared dispatch
  pipeline for decryption, challenge handling, and signature verification.
- Isolated bearer token resolution into client assertion, direct, and cached
  modes within the transport module.

### Breaking changes

- `MessageSender.sender_id` is now `Option<UserId>` and `Message.mentions` is now
  `Vec<Mention>`; code reading these fields as raw `serde_json::Value` must update.
- Removed the unsupported and placeholder event modules; references to them no
  longer resolve.

## [0.1.1] - 2026-06-14

### Event parity

- Added Go-shaped typed IM event payload helpers for message readers,
  reactions, recalls, chat metadata, bot P2P entry, member lists, and
  topic/thread-aware message fields.
- Replaced raw or stale P2 event payload shapes with typed structs for
  contact, VC, CoreHR, Hire, application, drive, task, approval, calendar,
  ACS, mail, minutes, meeting room, payroll, and performance modules.
- Added missing Go-backed P2 event dispatcher registrations across the typed
  event parity slices.
- Added focused deserialization coverage for the new typed event payloads and
  null/empty payload handling.

### Cards and IM helpers

- Added typed helpers for interactive card content and raw request token access.
- Added typed IM topic and thread helpers for daemon/event routing flows.

### Fixes

- Accepted null IM event subfields without deserialization failures.
- Removed crates.io publishing from the GitHub release workflow so releases only
  create GitHub Release entries.

## [0.1.0] - 2026-06-13

Initial release of larksuite-oapi-sdk-rs, a Rust port of the
[larksuite-oapi-sdk-go](https://github.com/larksuite/oapi-sdk-go) Go SDK.

### Core

- Self-built and marketplace app authentication with automatic token
  management, caching, and retry on token expiry
- Client assertion provider (JWT bearer grant) for secretless deployments
- OAuth 2.0 authorization code exchange and refresh token rotation
  (`AccessToken` client under `authen.v1`)
- Configurable HTTP client with timeouts, default headers, retry policy,
  and proxy routing via `TargetInfo`
- Dial and server-timeout retry with configurable max retries
- `serde`-based typed API request and response infrastructure with
  strongly-typed `CodeError` parsing

### REST services

56+ service modules covering:

- Admin, ACS, Aily, Application, Attendance, Auth, Baike, Bitable,
  Calendar, Contact, CoreHR, Docs, Docx, Drive, EHR, Event, Gray Swan,
  Helpdesk, Hire, HumanAuth, IM, Lingji, Mail, MDM, Meeting Minutes,
  OKR, Passport, Pay, People, Performance, Personal, Report, Room,
  Search, Security, Sheets, Speech, Survey, Task, Tenant, Translate,
  Trust, VC, Verification, Wiki

### Event dispatch

- AES-256-CBC decryption with SHA-1 and SHA-256 signature verification
- `EventDispatcher` with P1 (event.type) and P2 (header event_type)
  protocol support
- `CardActionHandler` with URL verification and typed `CallbackAction`
- Type-safe `CustomResp` for returning custom responses to Lark
- 200+ typed event structs under the `events` module

### WebSocket (feature `ws`)

- Persistent long-connection WebSocket client with protobuf-framed
  messages, fragment reassembly, and ping/pong keepalive
- Server-side reconnect configuration (interval, nonce, count)
- Handshake error header parsing (`Handshake-Status`,
  `Handshake-Msg`, `Handshake-Autherrcode`) matching Go SDK
- Custom headers builder for the bootstrap HTTP request
  (Go SDK `WithHeaders`)

### Card builder

- Fluent `Card` builder (`card` module) for constructing interactive
  Lark message cards
- `MessageCard` legacy builder for IM card messages
- Full i18n support across 16 locales on both text and element levels
- Color templates, multi-column layouts, form elements, and chart
  markdown support

### Axum adapter (feature `axum`)

- `axum_handler` module for integrating event and card action handlers
  into Axum HTTP servers

### Requirements

- Rust 1.95.0+, edition 2024

[0.5.0]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.5.0
[0.4.0]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.4.0
[0.3.14]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.14
[0.3.13]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.13
[0.3.12]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.12
[0.3.11]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.11
[0.3.10]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.10
[0.3.9]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.9
[0.3.8]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.8
[0.3.7]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.7
[0.3.6]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.6
[0.3.5]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.5
[0.3.4]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.4
[0.3.3]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.3
[0.3.2]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.2
[0.3.1]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.1
[0.3.0]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.3.0
[0.2.2]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.2.2
[0.2.1]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.2.1
[0.2.0]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.2.0
[0.1.2]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.1.2
[0.1.1]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.1.1
[0.1.0]: https://github.com/adamcavendish/larksuite-oapi-sdk-rs/releases/tag/0.1.0
