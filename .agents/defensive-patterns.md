# Defensive patterns for agents

Use the sections that apply to your change. Each describes a failure that
can survive compilation and a way to expose it. For general conventions,
see the [Rust coding standards](../contributing/rust-coding-standards.md).

## REST contracts

- **Check each operation against its own contract.** Cite the platform
  documentation or a merged upstream change in the Go SDK or Lark CLI.
  Separate the CLI's HTTP exchange from its display defaults and
  follow-up actions. For example, [Spark metrics](../src/service/spark/v1/runtime/metrics.rs)
  send seconds as strings and omit `app_env`. [Log and trace searches](../src/service/spark/v1/runtime/query.rs)
  use nanoseconds and set `app_env` to `runtime`. Assert the exact JSON and
  preserve gaps in [runtime results](../tests/spark_runtime.rs).
- **Test absence separately from an explicit value.** Compare omitted, false,
  zero, empty and null wherever the endpoint distinguishes them. Check the
  URL and JSON independently. [Contact search](../tests/calendar_contact_drive_cases/contracts/user_search.rs)
  covers filter-only requests and pagination outside the body.
- **Keep IDs in one path segment.** Use `validate_path_id` for required IDs
  and pass the original value to `path_param`. Test a slash, a percent sign
  and Unicode for single encoding. Reject blank IDs, `.` and `..` before
  token lookup. See [request helpers](../src/service/common.rs) and the
  [URL construction tests](../src/transport.rs).

## Credentials and replay

- **Exercise conflicting credentials.** For a user-only JSON endpoint, use
  [`validate_user_json`](../src/service/common.rs). Check missing and blank
  user tokens, an `Authorization` override in either header map and
  `file_download`. Assert zero requests for invalid input, including token
  requests. See [Base record validation](../tests/base_cases/records.rs).
- **Count resource requests separately from token requests.** For a
  single-attempt write, `without_replay()` must prevent retries, redirects
  and resending after token rejection. Try a 504, a redirect and an expired
  token. For [IM writes](../tests/im_message_flows.rs), cover absent, blank
  and nonblank UUIDs before relying on server deduplication.
- **Keep the caller's identity.** A rejected explicit token must never
  trigger a fallback to managed credentials. For eligible managed requests,
  [test refresh](../tests/transport_cases/token_refresh.rs) in the same scope,
  within the attempt budget. Stop on an unchanged token or a second rejection.
- **Check both logical and resolved URLs.** Route SDK-owned platform URLs
  through the [resolver](../src/url_resolver.rs). Preserve external signed
  URLs and user-facing verification links. Bind each fresh [DPoP proof](../docs/dpop.md)
  to the effective target and never follow redirects with it. Verify that a gateway rewrite
  leaves the configured [assertion audience](../docs/marketplace-client-assertion.md)
  intact. See [routing tests](../tests/transport_cases/url_resolver.rs).

## Responses and diagnostics

- **Route every SDK failure through `LarkError` with value-typed payloads.**
  Extract foreign errors (`aioduct`, `serde_json`, `std::io`, `base64`, `ws`)
  at crate boundaries instead of synthesizing `aioduct::Error::Other` or
  matching `error.to_string()`, keep retry/dispatch control flow in
  module-private `*Outcome` / `*Disposition` / `*Rejection` types, and never
  add `Result` aliases. Check [error-architecture.md](error-architecture.md)
  for the taxonomy map, boundary conversions, and review checklist.
- **Exercise HTTP and platform failures independently.** Send HTTP 200 with
  a nonzero code and a valid JSON `data` value of the wrong type. Verify that
  [response decoding](../src/resp.rs) preserves the platform error. Check
  non-2xx status handling too.
  For batches, preserve per-item failures and missing results as returned.
  See [Base record responses](../tests/base_cases/records.rs).
- **Test redaction through typed and raw calls.** Check the
  [sensitive route classifier](../src/transport/diagnostics.rs) with gateway
  prefixes, literal and encoded dot segments and an unrelated nearby route.
  Put distinctive fake values in IDs, bodies and echoed server errors. Check
  captured tracing output and error `Debug` and `Display` for leaks. Preserve
  the numeric code and available diagnostic ID. Successful raw bytes can
  still contain private data. See [API errors](../docs/api-errors.md#sensitive-requests)
  and [Spark diagnostics tests](../tests/spark_runtime.rs).

## Pagination and file transfers

- **Treat cursors as opaque.** Resume from a supplied cursor, then send
  the server's next token unchanged. Test empty pages, limits and a repeated
  cursor. A stalled iterator must stop without yielding a duplicate page.
  See [IM iterator tests](../tests/im_cases/iterator.rs).
- **Inspect multipart bytes.** Check the boundary in the request header,
  field names, filename, metadata and exact binary content. Include non-UTF-8
  bytes. See [multipart request tests](../tests/request_contract_alignment.rs).
- **Prove streaming with a stalled body.** Hold the final chunk back using
  [loopback fixtures](../tests/common/mod.rs) and read the first chunk.
  Keep ordinary successful downloads streaming. Where an endpoint checks
  for JSON errors, bound the read and deliver any consumed file bytes exactly
  once. See [Spark archive tests](../tests/spark_cases/export.rs).

## Webhooks and WebSockets

- **Authenticate before dispatch.** With token-only HTTP authentication,
  test top-level `token` for v1 and `header.token` for v2, including
  callbacks. Challenges use the top-level token. Check the wrong location
  with `skip_sign_verify` enabled. Keep encrypted event SHA256 and legacy
  card action SHA1 verification separate. See [webhook tests](../tests/webhooks_cases/auth.rs).
- **Rotate credentials between requests.** Resolve one complete snapshot
  per HTTP request. Rotate during an in-flight request and fail the next
  lookup. Assert that provider failure rejects the request without falling
  back to constructor credentials. See [credential tests](../tests/webhooks_cases/credentials.rs)
  and the [rotation contract](../docs/events-and-channels.md#http-webhook-authentication-and-credential-rotation).
- **Keep trusted dispatch private.** WebSocket delivery bypasses HTTP
  credential lookup. Check frame fields against [ws.proto](../proto/ws.proto)
  and verify acknowledgement IDs and callback bytes in [ws.rs](../src/ws.rs).
  Test [reconnect and shutdown](../tests/ws_tenant_token.rs) with a pending
  token provider.

## Features and reference checks

- **Build isolated features.** Run `just test-bare-messaging` and check
  [CI's dependency assertions](../.github/workflows/ci.yml) for `prost` and
  `tokio-tungstenite`. Use `just build-all` to exercise `axum` alone and both
  `messaging,ws` and `channel`. Only the latter enables the channel API.
- **Verify payloads beyond route coverage.** The [Go parity reports](../docs/go-compatibility.md)
  check request wiring and event registrations. Test request bodies, event
  fields and decoding with independent fixtures. Regenerate affected reports
  with the documented generators, review their diffs and run the corresponding
  `just go-rust-service-parity-check` or `just go-rust-event-parity-check`.
- **Check embedded cards independently.** Follow the [card protocol workflow](../docs/card-protocol.md)
  before editing a component. Update the correct version's inventory and
  [exact JSON fixtures](../tests/fixtures/card_protocol/), including relevant
  callbacks. Run the [aggregate reference check](../contributing/rust-coding-standards.md#verification)
  with the Go SDK and CLI revisions pinned in CI.
