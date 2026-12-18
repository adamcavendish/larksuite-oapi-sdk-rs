# Error architecture for agents

Implementation and review reference for `larksuite-oapi-sdk-rs`'s value-typed
error model. Normative crate rules live in the
[Rust coding standards](../contributing/rust-coding-standards.md#errors-and-diagnostics);
this document maps where each failure lives, how foreign errors convert at
crate boundaries while preserving sensitive-request redaction, which legacy
shapes are being retired, and what reviewers must verify.

## Placement decision table

Choose the representation from the role of the failure:

| Role | Representation | Naming | `std::error::Error` |
| --- | --- | --- | --- |
| General or small domain failure (1–4 variants) | Direct variant on `LarkError` (e.g., `IllegalParam`, `MaxRetries`, `OAuthTokenRejected`, `Io(IoError)`) | Variant on `LarkError` | Via `LarkError` |
| Self-contained domain/protocol subsystem (5+ structured variants) | Public `#[non_exhaustive]` payload-only sub-enum on `LarkError` + accessor (internal helpers within that subsystem may return `Result<T, <Subsystem>Error>`) | `pub enum <Subsystem>Error` | Yes (`thiserror::Error`) |
| Documented offline validator or SPI boundary (`card::v1`/`v2` validators, `WebhookCredentialsProvider`, `DPoPClock`/`DPoPKeyStore`) | Value-typed domain error or payload-free security marker kept strictly at its documented boundary | `ValidationError`, `DPoPError`, `WebhookCredentialsError` | Yes (`thiserror::Error`) |
| Module-private token-refresh, retry, webhook-pipeline, or delivery-admission control flow | Module-private enum/struct pairing `LarkError` with control metadata (e.g., `RequestAttempt`, `DispatchOutcome`, `PipelineResult`, `ChannelDecision` / `RejectEvent`) | `*Outcome`, `*Disposition`, `*Rejection` | No |
| External trait requiring `std::error::Error` (custom WebSocket dialer hooks or stream adapters) | Minimal file-private adapter marker, converted to structured `LarkError` before leaving that file | File-private adapter type | Yes (file-local only) |

## Target public sub-enum and boundary map

Public sub-enums under `LarkError` stay strictly payload-only (`pub fn` on SDK
clients and services returns `Result<T, LarkError>`) and follow the value-typed
contract (`Clone + Debug + PartialEq + Eq + thiserror::Error`,
`#[non_exhaustive]`) defined in the
[Rust coding standards](../contributing/rust-coding-standards.md#errors-and-diagnostics):

| Type | Owning domain / protocol boundary | Accessor / surface | Feature / availability |
| --- | --- | --- | --- |
| `CodeError` | Lark/Feishu Open Platform business error envelope (`code`, `msg`, `CodeErrorInfo`, `log_id`) | `code_error()`, `api_code()`, `log_id()` on `LarkError` | Always compiled |
| `DPoPError` | RFC 9449 DPoP proof signing, URL binding, clock, and key-store failures | `dpop()` on `LarkError` (also SPI return on `DPoPClock` / `DPoPKeyStore`) | Always compiled |
| `TransportError` | HTTP status, timeout phase, dial/DNS/TLS, redirect, body/stream, and sensitive-response decode failures extracted from `aioduct` | `transport()` on `LarkError` | Always compiled |
| `EventError` | Webhook authentication, signature/decryption, callback parsing, and `ws`-gated WebSocket handshake/frame/reconnect failures | `event()` on `LarkError` | Always compiled (`ws` variants gated with `#[cfg(feature = "ws")]`) |
| `card::v1::ValidationError` / `card::v2::ValidationError` | Offline Card JSON 1.0 (18 variants) and 2.0 (71 variants) schema validation + `ValidationDiagnostic` / `CardValidationError` | Direct return from offline `Card::validate` / `CardDocument::new` | Always compiled |
| `WebhookCredentialsError` | Payload-free security boundary preventing credential leakage from `WebhookCredentialsProvider::credentials` | Direct return on `WebhookCredentialsProvider` trait (mapped into `LarkError` at dispatch) | Always compiled |

Small value carriers without a large variant tree (`IoError { kind, os_code, message }`,
`OAuthTokenRejected`, pagination-cursor stalls, client-assertion or
registration failure kinds) live directly as payloads on `LarkError` variants.

Custom low-level dialer callbacks (`WsClient::websocket_connector` and
`websocket_connector_with_headers`) remain a documented transport hook behind
`#[cfg(feature = "ws")]`; convert returned `tokio_tungstenite::tungstenite::Error`
values into structured `EventError` / `LarkError` payloads before leaving
`src/ws.rs` and avoid private `Result` aliases in their public `where` bounds.

## Foreign-error boundary extraction

Extract every policy-relevant signal where a foreign error enters the SDK, and
apply the [sensitive request redaction rules](../docs/api-errors.md#sensitive-requests)
at the same boundary so private IDs, tokens, bodies, and echoed server text
never populate structured error fields, `Debug`, or `Display`:

| Foreign source | Signals extracted at boundary | Target destination |
| --- | --- | --- |
| `aioduct::Error` / `aioduct::SendError` | Extract HTTP status code, timeout phase (connect/read/write/total), dial/DNS/TLS/connection kind, redirect or body-stream failure, and redaction-safe diagnostic message (never synthesize `aioduct::Error::Other` for SDK domain failures) | `LarkError::Transport(TransportError)` (or `ClientTimeout` / `ServerTimeout` / `DialFailed`) |
| `serde_json::Error` | Extract decode vs encode phase, category, and line/column on non-sensitive routes; emit a dedicated sanitized decode failure with zero raw payload text on sensitive routes | Structured codec variant on `LarkError` (or `DPoPError` / `EventError`) |
| `std::io::Error` | Extract `kind: io::ErrorKind`, `os_code: raw_os_error()`, and context-safe message | `LarkError::Io(IoError)` (including local file uploads and gzip registration encoding) |
| `base64::DecodeError` | Extract decode failure kind (invalid byte, invalid length, invalid padding) without echoing sensitive input bytes | Structured decode variant on `LarkError` (retiring raw `base64::DecodeError` on `SlideImage::decode`) |
| `tokio_tungstenite::tungstenite::Error` / `prost::DecodeError` | Extract WS handshake HTTP status, close/frame/transport failure, or protobuf frame decode failure under `#[cfg(feature = "ws")]` | `LarkError::Event(EventError)` |
| `url::ParseError` / `http::Error` / `InvalidHeaderName` / `InvalidHeaderValue` | Map directly to structured URL, header, or request validation variants (redacting secret header values) | `LarkError::IllegalParam` / `DPoPError` / request validation variant |
| `aes` / `cbc` (`InvalidLength`, `UnpadError`), `p256::ecdsa::Error`, `FromUtf8Error` / `Utf8Error` | Extract cryptographic or UTF-8 failure kind without echoing ciphertext, keys, or decrypted plaintext | `LarkError::Crypto` / `DPoPError` / `EventError` |
| `tokio::time::error::Elapsed` / `tokio::task::JoinError` | Extract timeout phase or task cancellation/panic status | Timeout or `EventError` variant on `LarkError` |

## Legacy surfaces being retired during convergence

Pre-existing modules still contain legacy shapes until convergence finishes.
Keep edits to adjacent code clean by routing new failure paths through
structured value types rather than extending these legacy items:

- **Legacy `LarkError` & `DPoPError` shapes (retiring):** missing `Clone`,
  `PartialEq`, `Eq`, and `#[non_exhaustive]` on `LarkError`, `DPoPError`,
  `CodeError`, and `WebhookCredentialsError` (missing `PartialEq`/`Eq`);
  missing `LarkError` classifiers (`api_code()`, `log_id()`, `code_error()`,
  `status()`, `is_timeout()`, `is_rate_limited()`, `is_retryable()`); embedded
  foreign variants `LarkError::Http(#[from] aioduct::Error)`,
  `LarkError::Json(#[from] serde_json::Error)`, and
  `DPoPError::Serialize(#[from] serde_json::Error)`.
- **Legacy synthesized `aioduct::Error::Other` catch-alls (retiring):**
  `ApiResp::invalid_sensitive_response` (`src/resp.rs`),
  `PageIteratorState::accept_page` (`src/service/common.rs`, masking a stalled
  pagination cursor as `io::ErrorKind::InvalidData`), and
  `redact_provider_error` (`src/ws.rs`).
- **Legacy opaque `String` buckets and text classifiers (retiring):** the 11
  `String`-tuple variants on `LarkError` (`IllegalParam`, `Event`,
  `Registration`, `Token`, `ClientAssertion`, `DPoPBinding`, `Crypto`,
  `RateLimited`, `ServerTimeout`, `ClientTimeout`, `DialFailed`), stringifying
  `DPoPError` into `LarkError::DPoPBinding` in `src/config.rs` and
  `src/token.rs` instead of `DPoPProof`, and substring checks
  `error.to_string().contains("authorization_pending" | "slow_down")` in
  `src/service/authen/v1.rs`.
- **Legacy standalone, inverted, dead, or leaked public errors (retiring):**
  `ExportAppError` (`src/service/spark/v1.rs`, wrapping `LarkError` for one
  endpoint), unused dead `RegisterAppError` (`src/registration.rs`) and
  `AccessTokenError` (`src/service/authen/v1.rs`), leaked `std::io::Error` in
  `FormDataBuilder::file_by_path` (`src/req.rs`), leaked `base64::DecodeError`
  in `SlideImage::decode` (`src/service/slides_ai/v1.rs`), private
  `WsConnectResult` alias in `src/ws.rs`, and `ChannelState::begin_delivery`
  returning `Result<_, RejectEvent>` as internal control flow
  (`src/channel/state.rs`).
- **Legacy hand-written `Display` + `std::error::Error` impls (retiring):**
  manual impls on `CodeError` (`src/resp.rs`), `RegisterAppError`
  (`src/registration.rs`), `AccessTokenError` (`src/service/authen/v1.rs`),
  `card::v1::ValidationError` (`src/card/v1.rs`), and
  `card::v2::{ValidationError, ValidationDiagnostic, CardValidationError}`
  (`src/card/v2.rs`).

## Review checklist

Verify every item before approving any PR that adds, modifies, or classifies
errors:

- [ ] Every added or modified fallible SDK API returns `Result<T, LarkError>`
      (or `T` directly when infallible), excluding only offline Card JSON
      validators, `WebhookCredentialsProvider`, `DPoPClock`/`DPoPKeyStore` SPI
      traits, and low-level custom WebSocket dialer callbacks.
- [ ] Zero new `Result` type aliases (public or private) are introduced.
- [ ] Every newly added error type (excluding file-private foreign-trait
      adapters)—and every error type whose convergence is complete—derives
      `Clone`, `Debug`, `PartialEq`, `Eq`, and `thiserror::Error` with
      `#[non_exhaustive]` and owned structured fields (zero `Arc` clone
      wrappers, `Box<dyn std::error::Error>`, or foreign error fields).
      Mid-convergence edits to an unconverted type keep every newly added
      variant payload value-typed (`Clone + PartialEq + Eq`).
- [ ] Every public sub-enum owns a self-contained domain/protocol boundary,
      carries 5+ structured variants, stays payload-only with a `LarkError`
      accessor (outside documented offline validator/SPI boundaries), and is
      marked `#[non_exhaustive]`.
- [ ] New failure paths use explicit domain variants on `LarkError` (or its
      owning sub-enum) with direct pattern matching—zero new synthesized
      `aioduct::Error::Other` sites, `error.to_string().contains(...)`
      classifiers, or cross-module `downcast_ref` lookups.
- [ ] Module-private retry, token-refresh, dispatch, and admission carriers are
      named `*Outcome`, `*Disposition`, or `*Rejection`, embed `LarkError` when
      carrying a failure, and do not implement `std::error::Error`.
- [ ] Sensitive routes preserve the
      [sensitive request rules](../docs/api-errors.md#sensitive-requests):
      structured fields, `Debug`, and `Display` retain numeric codes and
      diagnostic IDs without leaking IDs, tokens, request/response bodies, or
      echoed server errors.
- [ ] Feature gates (`ws`, `messaging`, `channel`, `axum`) stay symmetric
      across error enums, accessors, match arms, and tests, keeping bare
      `messaging` free of `prost` and `tokio-tungstenite`.
- [ ] User-facing error docs ([docs/api-errors.md](../docs/api-errors.md)) and
      guide doctests are updated when observable error behavior changes.
- [ ] Unit tests cover `Clone` and `PartialEq` for every newly value-typed
      error or variant, asserting that semantically distinct failures compare
      unequal.
