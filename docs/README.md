# Documentation

This directory holds detailed operational guides for the SDK. The root
[README](../README.md) remains the shortest path to installation, quick start,
examples, features, and coverage.

- [Upgrading to 0.5.0](migration-0.5.md) maps the previous IM, event, card
  and error APIs to their replacements and explains how to recover a write.
- [Upgrading to 0.4.0](../README.md#migration-from-03) covers changed imports,
  error handling, request fields and retries.
- [Tutorial: build a Lark / Feishu bot](tutorial-build-a-feishu-bot.md) is a
  newcomer walkthrough for receiving and replying to messages over a WebSocket
  long connection, without exposing a public callback URL.
- [Typed service operations](typed-service-operations.md) maps HTTP routes to
  Rust methods, token kinds and examples for compatibility endpoints.
- [Go service and event compatibility](go-compatibility.md) covers raw
  requests, the compatibility bridge, and reproducible Go-to-Rust checks.
- [Admin AI usage](admin-ai-usage.md) covers tenant usage logs, time units and pagination.
- [Agent conversations](agent-conversations.md) covers file uploads, user queries,
  streaming replies, explicit resume, interruption, session management and
  message history.
- [Coworker conversations](coworker-conversations.md) covers AI coworker
  sessions, snapshots, incremental updates and streaming assistant replies.
- [CoreHR workflows](corehr-workflows.md) covers onboarding, severance pay,
  department and probation searches, and related events.
- [Cards](cards.md) covers versioned Card JSON delivery, CardKit streaming,
  published Card Builder templates, and callbacks.
- [Application scopes](application-scopes.md) checks tenant and user grants
  against a single read-only scope list.
- [API errors](api-errors.md) explains raw and effective error messages,
  structured diagnostics, and compatibility notes.
- [Card protocol alignment](card-protocol.md) defines the source hierarchy and
  verification workflow for Card JSON, card callbacks, and CardKit mutations.
- [Long messages](long-messages.md) covers UTF-8 and wire limits, Markdown
  fences, partial delivery, reconciliation and throttled text edits.
- [Events, WebSockets, and channels](events-and-channels.md) covers webhook
  dispatch, long connections, trusted user channels, replies, and updates.
- [Creating and reading calendar events](events-and-channels.md#creating-and-reading-calendar-events)
  covers retry behavior, attendees, meeting settings and meeting notes.
- [Event descriptions, attachments and check-in settings](events-and-channels.md#writing-descriptions-attachments-and-check-in-settings)
  covers Markdown, file tokens, notifications and single-attempt updates.
- [Reading calendar occurrences](events-and-channels.md#reading-calendar-occurrences)
  covers large calendar views, dense windows and recurring series pagination.
- [Deleting events and replying to invitations](events-and-channels.md#deleting-events-and-replying-to-invitations)
  covers cancellations, exception cleanup, already deleted events and RSVP.
- [Managing event attendees](events-and-channels.md#managing-event-attendees)
  covers invitations, typed removal, room forms and invited chat members.
- [Calendar event search and sharing](events-and-channels.md#finding-and-sharing-events)
  covers filtered searches and retrieving share links.
- [Contact user search](../src/service/contact/v3/user_search.rs) shows how
  to search by keyword, open IDs and contact filters with a user token.
- [Personal profiles](../src/service/contact/v3/profiles.rs) shows how to
  request personal statuses and signatures with a user token.
- [Per-user bot menus](bot-menus.md) covers menu actions, nested items,
  user ID types and click events.
- [Typed identifiers](identifiers.md) covers migration from 0.4, incoming
  identity fields, message relationships and Docx plain text.
- [IM chats and feed groups](im-chat-and-feed-groups.md) covers group and message
  searches, scoped references, merged forwards, history windows and pagination,
  batch reads, attachment downloads, bot and folder lookups,
  personal flags, feed shortcuts, chat preferences, group rules, and membership changes.
- [OAuth SSO](oauth-sso.md) covers Feishu and Lark browser authorization,
  Bearer and DPoP device authorization, token refresh, and user identity lookup.
- [Marketplace ClientAssertion authentication](marketplace-client-assertion.md)
  covers app-secret-free tenant-token exchange for marketplace applications.
- [DPoP](dpop.md) covers opt-in proof modes for registration, OAuth, and
  resource requests, plus key stores, rotation, and clock correction.
- [Attendance queries and reports](attendance-user-tasks.md) covers partial
  results, reused employee numbers, overtime shifts, statistics, report views
  and deleting archived rows.
- [Mail drafts](mail-v1-drafts.md) covers replacing and reviewing saved EML,
  handling blocked submissions, scheduling delivery and cancelling a send.
- [Mail messages](mail-v1-messages.md) covers sending, per-recipient delivery
  status, recall, label and folder changes, Trash, batch reads, body decoding,
  resumable searches, bounded attachment downloads, sender lists and automatic replies.
- [Mail v1 user-mailbox threads](mail-v1-threads.md) covers conversation reads
  and how to change labels, move or trash conversations individually or in batches.
- [Spark app export](spark-app-export.md) covers streaming source archives,
  storage files, quotas, and app release lifecycle operations.
- [Spark apps](spark-apps.md) covers server-side owner and app filters,
  deletion, logs, traces, metrics, app analytics, AI credits, product availability,
  release decisions, key metadata, collaborator policy,
  [role reads](spark-apps.md#read-application-roles),
  [role and membership changes](spark-apps.md#manage-roles-and-membership)
  and Lark app bindings.
- [Spark business features](spark-features.md) covers feature switches and
  recovery using a caller-supplied idempotency key.
- [Spark app source browsing](spark-page-source.md) covers user-token source
  tree listing and raw source-file streaming.
- [Spark db sync](spark-db-sync.md) covers user-token Base-to-database sync
  previews, task lifecycle operations, and opt-in live verification.
- [Spark database audit](spark-db-audit.md) covers table audit status,
  paginated row changes, and audit settings.
- [Spark database migration](spark-db-migration.md) covers dev-to-online schema
  preview, irreversible apply, and caller-owned asynchronous status polling.
- [Spark cloud sessions](spark-sessions.md) covers user-token session lifecycle,
  queue-aware status, chat cancellation, and paginated replies.
- [Base v3 documents and sidebar blocks](base-v3-management.md) covers creating
  and copying a Base, organizing its sidebar and managing roles and permissions.
  It also covers record attachments, shared records and form submissions.
- [Base v3 schema reads](base-v3-schema.md) covers Base metadata, tables,
  fields, select options, button bindings and view settings.
- [Base v3 tables and fields](base-v3-tables.md) covers table and field
  writes, copy tasks and button workflow bindings.
- [Base v3 views](base-v3-views.md) covers creating, renaming and deleting
  views and replacing filters, sorting, groups, timelines and card covers.
- [Base v3 records](base-v3-records.md) covers record selection, search,
  change history, single and batch writes, and read-only live verification.
- [Base v3 application mode](base-v3-apps.md) covers CLI-proven workspace,
  BaseApp, page, and block operations with user credentials.
- [Base v3 sharing](base-v3-sharing.md) covers dashboard and form sharing
  reads and partial updates with user or tenant credentials.
- [Base v3 forms](base-v3-forms.md) covers form lifecycle, form questions,
  and the destructive question-removal contract.
- [Base visible fields](base-visible-fields.md) covers view and form field
  visibility and full-list ordering.
- [Base v3 workflows](base-v3-workflows.md) covers workflow lifecycle routes
  and their intentionally flexible workflow-definition JSON boundary.
- [Base v3 dashboards](base-v3-dashboards.md) covers dashboard and dashboard
  block CRUD, computed chart data, and server-side layout arrangement.
- [Base v3 field extensions and record share links](base-v3-field-extensions.md)
  covers extension configuration, cell updates, and partial batch share-link
  results.
- [Meeting search, notes and transcripts](vc-meetings.md) covers finding
  meetings, checking document availability and reading unified transcripts.
- [Participant and host changes](vc-meetings.md#check-participant-and-host-changes)
  covers individual invitation and removal results and rejected host changes.
- [VC meeting bots](vc-bots.md) covers event queries, joining and leaving meetings,
  messages, countdowns, active meetings, invitations and ending a meeting as host.
- [Unified KMS](unified-kms.md) covers tenant-scoped autonomous-key lifecycle,
  deletion plans, recovery, and import material.
- [Drive media previews](drive-media-preview.md) covers discovering ready
  artifacts and downloading the selected file version.
- [Drive token lookup](drive-token-lookup.md) covers underlying object metadata
  resolution without implicit download or export.
- [Wiki deletion](drive-files.md#deleting-wiki-nodes-and-spaces) and
  [moving documents into Wiki](drive-files.md#moving-drive-documents-into-wiki)
  cover explicit deletion targets, subtree handling and task results.
- [Moving from Wiki to Drive](drive-files.md#moving-from-wiki-to-drive) covers
  root folder lookup, destination selection and asynchronous move results.
- [File downloads](file-downloads.md) covers VC exports, ACS photos and
  CoreHR documents, including electronic signature files.
- [Drive files and storage](drive-files.md) covers file history, version downloads,
  restores and deletions, access requests, secure labels, renames, comments and
  storage limits.
- [Generate Minutes from a Drive file](drive-files.md#generate-minutes-from-a-drive-file)
  covers submitting audio or video for transcription and reading the result link.
- [Reading a Minutes recording](drive-files.md#reading-a-minutes-recording)
  covers note IDs, pre-signed media links and viewing statistics.
- [Download a Minutes transcript](drive-files.md#download-a-minutes-transcript)
  shows how to save TXT or SRT bytes with optional speakers and timestamps.
- [Requesting access to Minutes](drive-files.md#requesting-access-to-minutes)
  explains how a user or app can ask for view or edit access.
- [Searching Minutes](drive-files.md#searching-minutes) shows how to locate
  recordings by keyword, creator, participant or creation time.
- [Reading Minutes artifacts](drive-files.md#reading-minutes-artifacts) covers
  summaries, chapters, to-do IDs, keywords and transcript text.
- [Create a Minutes clip](drive-files.md#create-a-minutes-clip) covers time ranges and asynchronous generation.
- [Editing Minutes](drive-files.md#editing-minutes) shows how to change a title,
  replace an AI summary and edit to-dos with a user token.
- [Transcript edits](drive-files.md#editing-a-minutes-transcript) covers speaker
  IDs, reassignment and per-word replacement counts.
- [Whiteboard SVG export](whiteboard-export.md) covers retrieving vector
  graphics with user or tenant credentials.
- [Mindnote nodes](mindnote-nodes.md) covers listing nodes, creating children
  and editing selected fields in an existing Mindnote.
- [Task search](task-search.md) covers task and task list searches, per-page
  notices and related tasks in update order.
- [Task agents](task-agents.md) covers registration, profile updates and
  appending task execution records with tenant credentials.
- [Docs AI document content](docs-ai.md) covers modern Docx content fetches,
  updates, and version-history operations with user or bot credentials.
- [Slides AI presentation content](slides-ai.md) covers XML presentation,
  slide image, and version-history operations with user or bot credentials.
- [OKR comments](okr-comments.md) covers selections, replies, edits, thread
  resolution and comment deletion.
- [OKR draft reads](okr-drafts.md) covers explicit draft views and pagination.
- [Examples](../examples/README.md) contains runnable service workflows.
