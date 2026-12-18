# Rust coding standards

Apply these conventions to new and changed Rust code in this SDK. Keep unrelated
cleanup separate. [Cargo.toml](../Cargo.toml) declares edition 2024 and Rust
1.95.0 as the minimum supported version. Check dependency and standard library
APIs against that baseline.

## Modules and imports

- Keep [lib.rs](../src/lib.rs) focused on crate documentation, modules, feature
  gates, public exports and guide doctests. Put client methods in `src/client/`,
  service operations in `src/service/<domain>/<version>` and shared HTTP policy
  in [transport](../src/transport.rs).
- Use standard Rust module discovery. Never use `#[path]` in source or tests.
  For example, `mod metrics;` in `src/service/spark/v1/runtime.rs` loads
  `src/service/spark/v1/runtime/metrics.rs`.
- Group imports at the top of the file, with blank lines between the standard
  library, dependencies and local modules. Sort each group. Use explicit
  imports in library code, integration tests and examples. Reserve
  `use super::*;` for local unit-test modules.
- Start private. Widen visibility only for the caller that needs it. Prefer
  named re-exports and check what an existing service facade already exports
  before adding a public helper. Preserve established import paths.

## Ownership and async work

- Borrow read-only data as `&str`, `&[T]` or `Option<&T>`. Use owned values
  when the callee stores or transfers them. Use `impl Into<String>` on setters
  that store strings and concrete types in internal helpers.
- Accept `impl IntoIterator` for traversal when callers would otherwise have
  to collect first. Return an iterator for lazy access or a `Vec<T>` when the
  operation already owns the collection.
- Borrow the client's configuration through its resource handle. Use `Arc`
  for actual shared ownership, such as a credential provider. Avoid cloning
  request bodies, headers or whole response trees to satisfy a lifetime.
- Move buffers into uploads. Pass download chunks on as `Bytes` when streaming.
  A buffered API and a streaming API have different memory and error contracts.
- Keep locks private to their owner. Release synchronous guards before
  `.await`. If an async lock must span I/O, document the operation it serializes
  and check cancellation and contention. Keep blocking work off Tokio workers.
- Prefer `async fn` for concrete operations. Reuse existing boxed future types
  at dynamic dispatch boundaries. Preserve the `Send` requirements of public
  traits and callbacks.
- Prefer safe Rust. For unavoidable `unsafe`, add a `// SAFETY:` comment
  explaining the invariant and why it holds at that site. Test the boundary.

## Public API and models

- Follow the existing `client.<service>().<resource>.<operation>()` convention.
  Use a named query or request type for optional filters and related arguments.
  Keep credentials and request-level options in `&RequestOption`.
- Require essential inputs in `new` and use consuming setters for optional
  inputs. Give ambiguous flags a named setter or enum. Mark new builders
  `#[must_use]` when discarding the returned value silently loses a change.
- Validate the complete request before I/O. Use ordinary integer inputs for
  counts and bounds, document units and check the endpoint's actual range.
  A documented zero or explicit `false` must survive serialization.
- Use typed structs for known fields and [JsonValue](../src/json.rs) for
  open-ended payloads such as record cells or telemetry dimensions. Keep
  `serde_json::Value` inside implementation and test boundaries for new APIs.
- For extensible public types, use private fields with constructors or
  `#[non_exhaustive]`. Adding this attribute to an existing exhaustive type
  can break downstream construction and matching. Review that migration
  explicitly. Preserve unknown server values when a vocabulary is open.
- When matching a non-exhaustive enum, name the known variants whose
  behavior matters. Use `if let` or `let ... else` for a single case.
- Document new public types, methods, fields and variants in English. State
  token kinds, known scopes, units, defaults, pagination, side effects and
  retry behavior where they affect callers. Include a working call for a
  new workflow. Keep comments and test names in English too.

## REST operations

Start with a neighboring operation in the same service version. For a compact
example, see [Contact user search](../src/service/contact/v3/user_search.rs).
It puts `page_size` in the URL and the filter in the JSON body. An omitted
filter and an explicit `false` have different meanings.

```rust
use larksuite_oapi_sdk_rs::service::contact::SearchUserQuery;
use serde_json::json;

let all_matches = SearchUserQuery::new().query("Alex").page_size(10);
let no_prior_chat = all_matches.has_contact(false);

assert_eq!(json!(all_matches), json!({"query": "Alex"}));
assert_eq!(
    json!(no_prior_chat),
    json!({"query": "Alex", "filter": {"has_contact": false}})
);
```

- Build typed calls through [RestRequest](../src/service/common.rs). Keep
  method, route template and supported token kinds visible at the call site
  or in a shared resource helper. Use `path_param`, `query`, `query_values`,
  `json_body` and `form_body` according to the wire contract.
- Choose replay behavior from the operation's effects. Use `without_replay()`
  for single-attempt writes. Document any idempotency key and its scope.
  Leave token acquisition, redirects, retries and tracing to the transport.
- Match the response envelope to the resource. For a standard typed response,
  pair `impl_resp!` with `send_response`. Use the corresponding v2 helpers
  where the existing API exposes an optional code envelope. Keep custom
  decoding local to endpoints with different wire shapes.
- Return one page from a page method. Use `PageQuery` and `PageIteratorState`
  where the protocol fits. Make extra reads, polling, writes and recovery
  explicit in the API. Keep the [raw and compatibility paths](../docs/go-compatibility.md)
  usable when a dedicated resource is added.

## Errors and diagnostics

- **Choose the return type by caller contract.** Return `Option<T>` for
  expected absence when no reason is needed, `T` directly when an operation is
  infallible by construction, and `Result<T, LarkError>` for fallible SDK
  operations when callers must distinguish or recover from failures. Pure
  offline Card JSON validators (`card::v1`, `card::v2`, `card::cardkit`),
  secret-redacted SPI traits (`WebhookCredentialsProvider`), and low-level
  custom WebSocket dialer callbacks keep their own documented error types.
- **Spell `Result<T, Error>` directly.** Never define or re-export a local
  alias for `Result`, including private aliases in public trait bounds.
- **Keep `LarkError` value-typed (`Clone + Debug + PartialEq + Eq`).** Every
  public error type in this crate (`LarkError`, `CodeError`, and public payload
  sub-enums) derives `Debug`, `Clone`, `PartialEq`, `Eq`, and
  `thiserror::Error`, and carries `#[non_exhaustive]`. Represent failures with
  owned structured payloads rather than opaque `String` buckets, catch-all
  `Other` wrappers, erased `Box<dyn std::error::Error>` aliases, or `Arc`
  wrappers added solely to imitate `Clone`; callers avoiding clones borrow
  `&LarkError`. Use `PartialEq` to keep the taxonomy honest: if two
  semantically distinct failures compare equal, refine the structured taxonomy.
- **Extract foreign errors at crate boundaries.** Convert dependency errors
  (`aioduct::Error`, `serde_json::Error`, `std::io::Error`,
  `base64::DecodeError`, `tokio_tungstenite`, `url`, `http`, crypto, and timer
  errors) into SDK-owned value-typed payloads where they enter the crate so
  third-party error types stay out of public error signatures and callers never
  parse formatted error text or rely on `downcast_ref`.
- **Preserve platform diagnostics and redaction contracts.** Return structured
  input validation errors (`IllegalParam`) before I/O. For platform failures,
  preserve the numeric code and available diagnostic ID (`log_id`). Follow the
  [sensitive request rules](../docs/api-errors.md#sensitive-requests) on every
  extracted error path so private IDs, tokens, bodies, and echoed server errors
  never enter structured fields, `Debug`, or `Display`.
- **Keep public subsystem sub-enums rare, self-contained, and payload-only.**
  Introduce `pub enum <Subsystem>Error` only when a subsystem (1) owns a
  self-contained domain or protocol boundary, (2) requires 5 or more distinct
  structured variants (1–4 variant failures live directly on `LarkError`), and
  (3) stays strictly payload-only—reachable through a `LarkError` variant and
  accessor, never as a standalone `pub fn` return type outside documented local
  validators or SPI traits—while following the same value-typed contract.
- **Use the same error hierarchy internally, and separate control-flow
  outcomes.** Internal fallible functions return `Result<T, LarkError>` (or
  `Result<T, <PublicSubEnum>>` within a subsystem). Name module-private retry,
  token-refresh, dispatch, or delivery-admission results `*Outcome`,
  `*Disposition`, or `*Rejection`—never `*Error` and never
  `impl std::error::Error`—embedding `LarkError` when carrying a failure. Only
  when a foreign trait signature requires `std::error::Error`, keep a minimal
  file-private adapter and convert it to a structured `LarkError` before
  leaving that file.
- **Use `thiserror` across non-test code.** Derive `thiserror::Error` instead
  of hand-writing `Display` and `std::error::Error`.
- **Handle failures without panicking.** Invalid input, transport failures, and
  malformed responses return `Result` or `Option`. Reserve `unwrap` and
  `expect` for tests and justified programmer invariants, and document any
  public panic condition under `# Panics`.

*Transitional note:* While existing modules converge onto the value-typed
`LarkError` model, legacy foreign-error variants (`LarkError::Http`,
`LarkError::Json`, `DPoPError::Serialize`), opaque `String` variants,
hand-written `Display`/`Error` impls, and standalone legacy error types still
exist in `src/error.rs` and adjacent modules. New error types, variants, and
call sites must follow the value-typed rules above without adding new foreign
error fields, synthesized `aioduct::Error::Other` wrappers, string-matching
classifiers, or local `Result` aliases.

## Features and tests

- Keep features additive. Gate modules, exports, implementations, examples
  and tests together. Set `required-features` for examples that depend on
  optional APIs. Update the [feature table](../README.md#cargo-features).
- Place private tests beside the implementation in `#[cfg(test)] mod tests`.
  Exercise public contracts through the existing domain test in `tests/`.
  Each top-level test file is a separate crate and incurs another link per
  feature combination. Share loopback fixtures via [tests/common](../tests/common/mod.rs).
- Name tests for an observable guarantee. Assert the exact method, encoded
  target, credential, body, request count and decoded result as applicable.
  Include failure cases. Use independent expected values so the test can
  catch a mistake in the request builder.
- Prefer controlled clocks or gated responses to sleeps. Keep process-wide
  environment changes isolated. Reserve `#[ignore]` with a reason for manual
  tests that require external setup.
- Use `no_run` for network examples. Register a guide's Rust examples in
  `guide_doctests` in [lib.rs](../src/lib.rs) under the right feature gates.
  Run doctests separately from nextest.

## Verification

Start with the affected test target. Choose the applicable checks from the
[Justfile](../Justfile) and [CI workflow](../.github/workflows/ci.yml).

| Change | Checks |
| --- | --- |
| Rust source or tests | `just fmt-check`, `just clippy`, focused `cargo test --locked --test <target>` |
| Shared behavior across services or features | `just test-all` |
| Public documentation or guide examples | `just doc-check`, `cargo test --doc --workspace --all-features` |
| Dependencies, public features or compiler compatibility | `just msrv`, `just build-all`, `just test-bare-messaging` |
| REST wiring or typed event registration | `just go-rust-service-parity-check` or `just go-rust-event-parity-check` |
| Reference inputs, extractors or card protocol | `just reference-alignment-check "$GO_SDK_DIR" "$LARK_CLI_DIR"` |

Use the [Go compatibility guide](../docs/go-compatibility.md) for reference
checkouts and regeneration. The aggregate reference check runs separately
from `just ci`. Reviewers also check API compatibility, authorization, replay
safety, ownership and the meaning of omitted fields.
