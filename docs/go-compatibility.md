# Go service and event compatibility

The Rust SDK uses the official Go SDK as a compatibility reference for REST
resources and typed webhook registrations. This guide covers the fallback path
for an uncovered endpoint and the checked-in evidence that keeps those
contracts aligned.

This is deliberately not a universal protocol-parity claim. The generated
checks inspect Go `service/*/*/resource.go` and typed event registrations; they
do not inspect embedded JSON protocols such as message cards. Each embedded
protocol needs its own source-of-truth inventory, fixtures, and CI gate. See
[Card protocol alignment](card-protocol.md) for the card workflow.

## Raw requests and the Go bridge

Prefer a dedicated service resource when one exists. Named `*_by_query` methods
keep request paths, filters and bodies explicit. The bridge preserves its
wire operations independently of Rust method signatures. See the
[0.5 migration guide](migration-0.5.md) for changes to positional arguments,
request bodies and responses.

The [typed operation index](typed-service-operations.md) lists the Rust
entry points and accepted tokens for the corresponding bridge routes.
For example, `client.event().connection().get(&option)` reads the live
connection count with a tenant token. The bridge remains available to
callers that already construct generic requests.

For an endpoint without a generated Rust resource, use `ApiReq` through the raw
request APIs. Typed resources, raw calls and `client.go_compatibility()`
start with a shared route policy. Typed methods can add validation and
limit retries or redirects. For example, Base role deletion makes one
attempt through `role().delete`. A raw DELETE on that route uses the
standard policy. Choose the [response checks](api-errors.md#typed-and-raw-responses)
you need when calling the raw APIs. See
[`examples/raw_api.rs`](../examples/raw_api.rs) and
[`examples/go_compatibility_endpoint.rs`](../examples/go_compatibility_endpoint.rs).

Both bridge methods return `JsonResp` and reject `file_download: true`.
For `GetSparkV1AppsByAppIdStorage`, use
`client.spark().app_storage.download_by_query` to retrieve the file.
Pass a user token and a `DownloadAppStorageQuery` with a file key or file URL.
The dedicated method checks the response and returns bytes in `DownloadResp::data`.

[Per-user bot menus](bot-menus.md) support typed and raw requests. POST
and DELETE each make one attempt. DELETE carries the user ID in JSON.

Mail limits direct sends, draft creation, draft submission, scheduled
send cancellation, recall and [folder and label creation](mail-v1-messages.md#mailbox-folders-and-labels)
to one POST attempt across typed, raw and compatibility requests. The same protection applies to single and batch
[message changes](mail-v1-messages.md#change-labels-move-messages-or-send-them-to-trash)
and [thread writes](mail-v1-threads.md), including the single-message
`PUT` for label and folder changes. Typed and raw requests also limit
[sender batches](mail-v1-messages.md#allowed-and-blocked-senders) and
[automatic reply updates](mail-v1-messages.md#automatic-replies) to one attempt.
For [recall](mail-v1-messages.md#recall-a-delivered-message),
the generic response's `success()` checks the platform code only. Inspect
`data.recall_status` for acceptance and query progress separately.
Check the [draft outcome](mail-v1-drafts.md#submit-a-reviewed-draft)
before treating an API success as an accepted submission.

## Compatibility metadata and service contracts

The GoCompatibility endpoint metadata is generated from the Go SDK's
`v3.6.1..v3.12.0` resource delta. `GoV397*` names and `go_v397()` accessors
remain as deprecated aliases. Regenerate or verify it with:

```sh
GO_SDK_DIR=/path/to/larksuite-oapi-sdk-go
go run ./tools/generate_go_compatibility_metadata.go --go-sdk "$GO_SDK_DIR" --from v3.6.1 --to v3.12.0
just go-compatibility-check "$GO_SDK_DIR"
```

The checked-in Go service contract catalog records the complete Go `v3.12.0`
request surface: source resource, receiver, operation, HTTP method, path, token
types, and upload behavior. It is a reproducible tooling input for future
service generation; it does not alter runtime request dispatch or generate Rust
resource implementations. It intentionally excludes platform APIs that the
pinned Go SDK has not generated, such as Application v7 slash commands.

```sh
GO_SDK_DIR=/path/to/larksuite-oapi-sdk-go
go run ./tools/generate_go_service_catalog.go --go-sdk "$GO_SDK_DIR" --revision v3.12.0
just go-service-catalog-check "$GO_SDK_DIR"
go run ./tools/generate_go_rust_service_parity.go
just go-rust-service-parity-check
```

`tools/go_rust_service_parity.json` compares the Go catalog with Rust's literal
and `format!`-based `RestRequest` wiring, forwarding request helpers, supported
macro-generated request methods, and the GoCompatibility bridge. It classifies
matches, bridge matches, metadata mismatches, missing Go contracts, and unsupported
request templates.
It is a deterministic request-contract baseline, not a generator for Rust
resource implementations.

Four [attendance report](attendance-user-tasks.md#read-statistics-and-update-views)
methods follow the [Go SDK update in #264](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/attendance/v1/resource.go).
The pinned v3.12.0 catalog still allows user tokens for archive report deletion
and requires tenant tokens to query statistics or read and update views.
Rust requires a tenant token for deletion and accepts either token for the
other three operations.

[CoreHR probation search](corehr-workflows.md) also follows the
[updated Go contract](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/corehr/v2/resource.go#L4156-L4162).
The pinned catalog requires a tenant token. Rust also accepts a user token.
The parity report lists the differences and the baseline test checks each
route and both token sets.

Verification reads accept a user or tenant token through both `get` and
`get_by_query`. The pinned catalog lists only tenant tokens for this GET.
Verification task creation and lookup keep their existing requirements.
See the [Go SDK declarations](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/verification/v1/resource.go).

Typed [Task searches](task-search.md) accept user and tenant tokens under
the [updated Task contract](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/task/v2/resource.go#L1133).
The pinned compatibility bridge still requires a user token for both
searches. Use the typed methods to search with a tenant token.

Compensation accepts a user or tenant token to list change reasons,
indicators, items and plans. The pinned catalog lists only tenant tokens
for these four reads. Other Compensation operations are unchanged.
See the [Go SDK declarations](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/compensation/v1/resource.go).

Spark app listing, source export and analytics queries accept user and tenant
tokens following the [current Go resources](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b49832e017650d922c8f6f36313bbba2885c/service/spark/v1/resource.go).
Both typed list methods use the current contract. The generated v3.12.0
bridge retains the older user-only list contract. The pinned catalog
predates source export and analytics queries.

Both VC meeting removal methods allow a user or tenant token, matching the
[updated kickout contract](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/vc/v1/resource.go#L581).
The pinned catalog lists only tenant tokens for this operation.

IM accepts a user or tenant token for file and image downloads, merged
forwarding and message updates. The pinned catalog lists only tenant
tokens for these operations. Pass the original message ID to `update`.
The SDK encodes the ID as one path segment.
See the [Go SDK declarations](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/im/v1/resource.go).

Forwarding helpers are identified from their `RestRequest::new` construction,
including method/path parameter positions and literal access-token metadata.
Zero-argument token helpers whose entire body is a literal token vector are also
read from their definitions.
Recognition does not depend on the helper name or service file name. The scanner
also follows module imports (including grouped imports, aliases, and glob imports)
when a free helper stays in a parent module and resource methods move to a child
file. A `mod.rs` file is scanned like other service source files.

The supported helper form contains one constructor and forwards method, path or
token parameters directly. Method helpers are resolved within their local
`impl` type. Dynamic metadata in recognized calls is reported as unparsed rather
than assigned default token types. This remains a source-pattern scanner, not a
complete Rust name resolver or interpreter.

## Typed webhook catalog

The checked-in Go event catalog records every typed P1 and P2 webhook route in
the same pinned Go revision. `tools/go_rust_event_parity.json` compares each Go
event key with the Rust `event_handlers!` registrations. It fails for a missing,
duplicate, or wrong-protocol Rust registration and reports Rust-only routes
without treating them as failures. It intentionally does not compare payload
field shapes.

```sh
GO_SDK_DIR=/path/to/larksuite-oapi-sdk-go
go run ./tools/generate_go_event_catalog.go --go-sdk "$GO_SDK_DIR" --revision v3.12.0
go run ./tools/generate_go_rust_event_parity.go
just go-event-catalog-check "$GO_SDK_DIR"
just go-rust-event-parity-check
```

CI runs `just reference-alignment-check` against pinned Go and Lark CLI
references. It runs the Go extractor tests and verifies compatibility metadata,
service contracts, webhook routes, both Rust parity reports, and the checked-in
embedded-protocol inventories and fixtures. Protocol families join this
aggregate gate instead of receiving parallel CI jobs.
