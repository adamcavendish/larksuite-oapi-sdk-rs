# AGENTS.md

`larksuite-oapi-sdk-rs` is an unofficial async Rust SDK for the Lark and Feishu
Open Platform. This repository contains one library crate. Use stable Rust,
edition 2024, with the minimum version declared in [Cargo.toml](Cargo.toml).

## Before changing code

- When planning, writing or reviewing Rust, follow the
  [Rust coding standards](contributing/rust-coding-standards.md).
- Before changing code or reviewing a PR, check the relevant sections of
  [Defensive patterns](.agents/defensive-patterns.md). Each section names the
  failure to test and points to a local example.
- Before adding, changing or reviewing error types, foreign-error boundary
  conversions or failure-recovery control flow, read
  [Error architecture](.agents/error-architecture.md).
- Use standard Rust module discovery. **Never use `#[path]` in source or tests.**
  Extend the existing domain integration test when splitting it would require
  a path override.
- For a new endpoint, identify the official contract or upstream implementation
  and check the typed resource, raw API and Go compatibility bridge separately.
  Keep CLI presentation and local configuration outside the SDK.

## Where to start

Read the guide for the behavior you are changing. Update it alongside any
user-visible change. The [guide index](docs/README.md) links individual services.

| Change | Read first |
| --- | --- |
| Client configuration and service accessors | [Builder](src/client/builder.rs), [service accessors](src/client/services.rs), [crate exports](src/lib.rs) |
| REST resources, raw calls and Go compatibility | [Compatibility guide](docs/go-compatibility.md), [request helpers](src/service/common.rs), [raw API](src/client/raw.rs) |
| Retries, redirects, credentials and diagnostics | [Transport](src/transport.rs), [gateway routing](README.md#enterprise-gateway-routing), [API errors](docs/api-errors.md) |
| OAuth, registration and token binding | [OAuth SSO](docs/oauth-sso.md), [ClientAssertion](docs/marketplace-client-assertion.md), [DPoP](docs/dpop.md) |
| Uploads and downloads | [Request bodies](src/req.rs), [Drive media](docs/drive-media-preview.md), [Spark streaming](docs/spark-app-export.md) |
| Webhooks, WebSockets and channels | [Delivery and authentication](docs/events-and-channels.md), [dispatcher](src/event.rs), [WebSocket frames](src/ws.rs) |
| Cards, callbacks and CardKit | [Card protocol workflow](docs/card-protocol.md), [usage guide](docs/cards.md) |
| Feature flags, examples and MSRV | [Cargo features](README.md#cargo-features), [examples](examples/README.md), [CI](.github/workflows/ci.yml) |

## Verification and handoff

- Run the focused test first. For example, use
  `cargo test --locked --all-features --test spark_runtime` for Spark runtime requests.
  Select additional [checks by change](contributing/rust-coding-standards.md#verification).
- Use synthetic fixtures and loopback servers. Keep live calls and ignored
  credentialed tests opt-in. Report what ran, what failed and what remains
  unverified. Keep secrets and tenant data out of all artifacts.
- Name worktree and PR branches `adamcavendish/<descriptive-name>`. Fold small
  review, test and documentation fixes into the commit that owns the behavior.
  For a pushed branch, record its remote OID before rewriting and use an
  explicit `--force-with-lease=refs/heads/<branch>:<expected-oid>` on update.
- Never close a pull request.
