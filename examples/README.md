# Examples

These examples are intentionally curated rather than generated from every
OpenAPI operation. They mirror the most common Go SDK sample patterns while
keeping each Rust example small enough to maintain.

Most examples use this shape:

- read credentials and resource IDs from environment variables
- build a `LarkClient` with `LarkClient::builder`
- create a `RequestOption::default()`
- call a typed service resource such as `client.im().message`
- use `*_by_query` methods when an API has several query parameters

## Upgrading a bot from 0.4

The [migration guide](../docs/migration-0.5.md) follows a reply from an
incoming event to its receipt. Try these examples without credentials.

- [Error handling](error_handling.rs) shows when to check a write outcome.
- [Card controls](card_controls.rs) builds validated forms and action rows.
- [Card actions](card_action_handler.rs) processes a synthetic click twice
  and queues the business action once.

## Core examples

| Example | Service | Scenario | Required env vars | Command |
| --- | --- | --- | --- | --- |
| `client_config` | LarkClient | Build default and tuned clients with Go-SDK-style builder options | optional `APP_ID`, `APP_SECRET` | `cargo run --example client_config` |
| `error_handling` | SDK errors | Distinguish timeouts, rejections and incomplete receipts before deciding whether to retry | none | `cargo run --example error_handling` |
| `platform_gateway` | Platform routing | Route SDK-owned platform requests through a trusted enterprise gateway | none for compilation | `cargo run --example platform_gateway` |
| `dpop_file_key_store` | DPoP | Implement application-owned persistent key storage and explicit rotation policy | none for compilation | `cargo run --example dpop_file_key_store` |
| `raw_api` | Raw OpenAPI | Call endpoints through `ApiReq` with path/query params and explicit token mode | `APP_ID`, `APP_SECRET`, `USER_ID`, `USER_ACCESS_TOKEN`, optional `CHAT_ID` | `cargo run --example raw_api` |
| `okr_draft_reads` | OKR v2 | Read draft objectives across pages without publishing | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, `OKR_CYCLE_ID` | `cargo run --example okr_draft_reads` |
| `spark_features` | Spark v1 | Enable the database feature and track the operation using the same key | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, `SPARK_APP_ID`, `SPARK_FEATURE_KEY` | `cargo run --example spark_features` |
| `spark_sessions` | Spark v1 | Poll an existing cloud session with queue-aware completion and a caller deadline | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, `SPARK_APP_ID`, `SPARK_SESSION_ID`, `SPARK_POLL_FALLBACK_MS`, `SPARK_POLL_TIMEOUT_SECS` | `cargo run --example spark_sessions` |
| `spark_page_source` | Spark v1 | List a creative app source directory and stream one source file | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, `SPARK_META_TOKEN`, `SPARK_SOURCE_PATH` | `cargo run --example spark_page_source` |
| `spark_db_sync` | Spark v1 | Safely preview a Base-to-database sync configuration with a user token | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, `SPARK_APP_ID`, `SPARK_DB_SYNC_CONFIG` | `cargo run --example spark_db_sync` |
| `base_v3_record_read` | Base v3 | Read Base table records with an offset-paginated, user-token request | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, `BASE_V3_BASE_TOKEN`, `BASE_V3_TABLE_ID` | `cargo run --example base_v3_record_read` |
| `base_v3_app_read` | Base v3 | Discover BaseApps in a workspace, then read their pages and optional blocks | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, `BASE_V3_WORKSPACE_TOKEN`, `BASE_V3_APP_TOKEN`, optional `BASE_V3_PAGE_ID` | `cargo run --example base_v3_app_read` |
| `docs_ai_fetch` | Docs AI v1 | Read modern Docx content, including comment metadata when enabled | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, `DOCS_AI_DOCUMENT_ID` | `cargo run --example docs_ai_fetch` |
| `slides_ai_read` | Slides AI v1 | Read XML presentation content with a user access token | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, `SLIDES_AI_PRESENTATION_ID` | `cargo run --example slides_ai_read` |
| `slides_ai_render` | Slides AI v1 | Render an XML slide fragment and decode the returned image bytes | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, optional `SLIDES_AI_RENDER_CONTENT` | `cargo run --example slides_ai_render` |
| `app_registration` | OAuth app registration | Create or update an app through the device-code registration flow | optional `APP_AVATAR_URL`, `CREATE_ONLY`, `EXISTING_APP_ID`, `REGISTRATION_DOMAIN`, `REGISTRATION_LARK_DOMAIN` | `cargo run --example app_registration` |
| `send_message` | IM v1 | Send a text IM message through the generated IM service | `APP_ID`, `APP_SECRET`, `CHAT_ID` | `cargo run --example send_message` |
| `card_controls` | Card JSON 2.0 | Print validated action, form, and streaming layouts offline | none | `cargo run --example card_controls` |
| `card_send` | Card JSON 1.0 | Validate and send an interactive card through IM v1 | `APP_ID`, `APP_SECRET`, `CHAT_ID` | `cargo run --example card_send` |
| `cardkit_stream` | CardKit | Send one entity, persist each write and close streaming mode. See [recovery](../docs/cards.md#deliver-and-finish-a-streaming-card) | `APP_ID`, `APP_SECRET`, `CHAT_ID`, new private `CARDKIT_CHECKPOINT_DIR` | `cargo run --features messaging --example cardkit_stream` |
| `card_template_send` | Card Builder | Send a published template with typed variables through IM v1 | `APP_ID`, `APP_SECRET`, `CHAT_ID`, `CARD_TEMPLATE_ID`, optional `CARD_TEMPLATE_TITLE` | `cargo run --example card_template_send` |
| `event_handler` | Event dispatcher | Handle encrypted HTTP callback events | none for compilation | `cargo run --example event_handler` |
| `card_action_handler` | Card callbacks | Verify a synthetic click, queue it once and acknowledge the duplicate | none (offline) | `cargo run --example card_action_handler` |
| `ws_client` | WebSocket bot | Queue received text events, reply with an idempotency UUID, and optionally attach a trusted user channel | `APP_ID`, `APP_SECRET`, optional `WS_CHANNEL_TAG`, `USER_ACCESS_TOKEN` | `cargo run --features ws --example ws_client` |
| `channel_send` | Messaging | Plan Markdown delivery and inspect progress after each part | `APP_ID`, `APP_SECRET`, `CHAT_ID`, optional `MESSAGE_UUID` | `cargo run --features messaging --example channel_send` |
| `channel_normalize` | Channel runtime | Apply admission policy and decode messages on a one-minute connection | `APP_ID`, `APP_SECRET` | `cargo run --features channel --example channel_normalize` |

## Generated service examples

| Example | Service | Scenario | Required env vars | Command |
| --- | --- | --- | --- | --- |
| `authen_oauth` | Authen v1 | Exchange an authorization code, refresh a user token, and fetch user info | `APP_ID`, `APP_SECRET`, `AUTH_CODE`, optional `REDIRECT_URI`, `REFRESH_TOKEN` | `cargo run --example authen_oauth` |
| `im_message_query` | IM v1 | Read one chat history page with optional Unix second bounds and an opaque cursor | `APP_ID`, `APP_SECRET`, `CHAT_ID`, optional `START_TIME`, `END_TIME`, `PAGE_TOKEN` | `cargo run --example im_message_query` |
| `im_upload_download` | IM v1 | Upload authorized files on a blocking worker, or download an existing image or file by key | `APP_ID`, `APP_SECRET`, optional `IMAGE_PATH`, `FILE_PATH`, `IMAGE_KEY`, `FILE_KEY` | `cargo run --features messaging --example im_upload_download` |
| `im_stream_download` | IM v1 | Resume interrupted IM file ranges, enforce an optional byte limit and publish the staged file after successful EOF | `APP_ID`, `APP_SECRET`, `MESSAGE_ID`, `FILE_KEY`, optional `RESOURCE_TYPE`, `OUTPUT_PATH`, `MAX_BYTES` | `cargo run --example im_stream_download` |
| `drive_files` | Drive v1 | List Drive files and optionally download/export files | `APP_ID`, `APP_SECRET`, optional `FOLDER_TOKEN`, `DRIVE_FILE_TOKEN`, `EXPORT_FILE_TOKEN`, `EXPORT_TICKET` | `cargo run --example drive_files` |
| `bitable_records` | Bitable v1 | List tables, views, and records with `PageQuery`; use `*_by_iterator` for lazy scans | `APP_ID`, `APP_SECRET`, `APP_TOKEN`, `TABLE_ID`, optional `VIEW_ID` | `cargo run --example bitable_records` |
| `sheets_read` | Sheets v3 | Fetch spreadsheet metadata and read a range | `APP_ID`, `APP_SECRET`, `SPREADSHEET_TOKEN`, optional `SHEET_RANGE` | `cargo run --example sheets_read` |
| `application_v6` | Application v6 | List and get applications with `lang` and `user_id_type` | `APP_ID`, `APP_SECRET`, optional `APPLICATION_APP_ID` | `cargo run --example application_v6` |
| `app_slash_commands` | Application v7 | List slash commands and optionally create one | `APP_ID`, `APP_SECRET`, optional `SLASH_COMMAND`, `SLASH_COMMAND_DESCRIPTION` | `cargo run --example app_slash_commands` |
| `bot_search` | Bot v4 | Search visible bots with a user access token | `APP_ID`, `APP_SECRET`, `USER_ACCESS_TOKEN`, optional `BOT_QUERY` | `cargo run --example bot_search` |
| `okr_v2` | OKR v2 | List OKR categories with the typed v2 resource | `APP_ID`, `APP_SECRET` | `cargo run --example okr_v2` |
| `calendar_events` | Calendar v4 | List calendars and events with pagination/time filters | `APP_ID`, `APP_SECRET`, `CALENDAR_ID`, optional `START_TIME`, `END_TIME` | `cargo run --example calendar_events` |
| `go_compatibility_endpoint` | Go compatibility bridge | Call a bridged endpoint that has not been promoted to a dedicated Rust resource | `APP_ID`, `APP_SECRET`, `NOTE_ID` | `cargo run --example go_compatibility_endpoint` |

## Mapping from Go SDK samples

Use this table when translating code from the official Go SDK sample tree.

| Go SDK path | Rust example or API | What to copy conceptually |
| --- | --- | --- |
| `sample/client/main.go` | `client_config` | `NewClient(..., With...)` maps to `LarkClient::builder(...).timeout(...).base_url(...).build()` |
| `sample/callrawapi/api.go` | `raw_api` | `larkcore.ApiReq` maps to `ApiReq`; `SupportedAccessTokenTypes` maps to `AccessTokenType` |
| `sample/api/im/im.go` | `send_message`, `im_message_query`, `im_upload_download`, `im_stream_download` | Prefer typed IM resources before raw calls |
| `sample/api/bitable2.go` | `bitable_records` | Use generated resources, `PageQuery`, or `*_by_iterator` for paginated Base records |
| `sample/api/sheets.go` | `sheets_read` | Use generated Sheets resources for metadata and value reads |
| `sample/api/application.go` | `application_v6` | Use versioned accessors such as `client.application_v6()` |
| `sample/event/event.go` | `event_handler` | Register typed event callbacks on `EventDispatcher` |
| `sample/ws/sample.go` | `ws_client` | Build a dispatcher, then start `client.ws_client(dispatcher)` with the `ws` feature |
| `sample/card/card.go` | `card_send`, `card_template_send`, `card_action_handler` | Use versioned `card::v1` or `card::v2` documents for Card JSON, `TemplateMessage<T>` for published templates, and `EventDispatcher::on_card_action_trigger` for callbacks |
| `sample/channel/main.go` | `channel_send`, `channel_normalize` | Use `messaging` for ordered delivery and `channel` for inbound admission and runtime policy |
| `sample/apiall/botv4`, `sample/apiall/okrv2` | `bot_search`, `okr_v2` | Prefer the dedicated typed resources; retain `go_compatibility` for endpoints not promoted to Rust resources |

## Typed resources vs GoCompatibilityEndpoint

Prefer dedicated typed resources when they exist. For example, use
`client.im().message.list_by_query(...)` for IM messages and
`client.drive().file.list_by_query(...)` for Drive files. These APIs expose
named request body structs, query structs, and typed response data.

Use `client.go_compatibility()` only for newer Go SDK endpoints that are bridged
in this crate but do not yet have a dedicated typed Rust resource. The bridge
preserves SDK token handling while accepting path parameters, query parameters, and an
optional JSON body. Prefer read-only endpoints while learning the bridge, then
move to mutating endpoints once the path and token mode are confirmed.
