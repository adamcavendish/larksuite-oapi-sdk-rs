# Integration tests

Each top-level file in [tests](../tests/) builds a separate test binary.
Use `--test` to select a binary and a module prefix to run part of it.
Cargo still builds the whole binary when you filter by module.

```sh
cargo test --locked --test hire
cargo test --locked --test hire hire_cases::agency_read::
cargo test --locked --test hire hire_cases::agency_read::hire_agency_read_responses_deserialize_and_send_filters -- --exact
cargo test --locked --all-features --test im im_cases::user_features::feed_groups::
```

Use `cargo test --locked --test hire -- --list` to see full test names.
Check the number of matches when updating a filter. A run with zero matches
can succeed.

## Updating a saved command

Find the previous target in the table. Use the target in the first column
with `--test` and prepend `<target>_cases::<module>::` to the old test name.
Keep any nested modules in the name. For example, `--test transport_mock`
becomes `--test transport transport_cases::http::`.

| Target and module list | Previous target → module |
| --- | --- |
| [api_types](../tests/api_types_cases/mod.rs) | `req` → `request`, `resp` → `response`, `error` and `json_value` keep their names |
| [auth](../tests/auth_cases/mod.rs) | `cache`, `token` and `dpop_user_oauth` keep their names |
| [base](../tests/base_cases/mod.rs) | Drop `base_v3_` for offline tests. Keep `bitable_iterator` |
| [calendar_contact_drive](../tests/calendar_contact_drive_cases/mod.rs) | `calendar_contact_drive` → `contracts`, `contact_iterator` and `drive_iterator` keep their names |
| [cards](../tests/cards_cases/mod.rs) | `card` → `document`, `card_builder_template` → `template`, `cardkit_mutations` → `mutations`, `cardkit_streaming` → `streaming` |
| [client](../tests/client_cases/mod.rs) | `client_builder` → `builder`, `pre_release_refactor` → `public_api`, `config` and `constants` keep their names |
| [corehr](../tests/corehr_cases/mod.rs) | `corehr_v2_workflows` → `workflows`, `corehr_offboarding_iterator` → `offboarding_iterator` |
| [documents](../tests/documents_cases/mod.rs) | `mindnote_task_agent`, `whiteboard_export` and `wiki_space_member_writes` keep their names |
| [events](../tests/events_cases/mod.rs) | Drop `_event` except for `im_event` and `mail_event`. The latter stays standalone |
| [hire](../tests/hire_cases/mod.rs) | Drop `hire_` except for `hire_event`, which runs under `events_cases::hire::` |
| [im](../tests/im_cases/mod.rs) | `bot_v4` → `bot`, `im_event` → `received`. Drop `im_` for `chat_join_requests`, `iterator` and `user_features`. Keep `im_message_flows` standalone |
| [service_contracts](../tests/service_contracts_cases/mod.rs) | `typed_domain_models` → `models`, `typed_service_contracts` → `requests` |
| [spark](../tests/spark_cases/mod.rs) | Drop `spark_` for modules in the linked list. The other Spark targets stay standalone |
| [transport](../tests/transport_cases/mod.rs) | `transport` → `options`, `transport_mock` → `http`, `transport_token_refresh` → `token_refresh`, `http_mock_requests` → `mock_requests`. Keep `url_resolver` |
| [webhooks](../tests/webhooks_cases/mod.rs) | `webhook_auth` → `auth`, `webhook_credentials` → `credentials`, `event_dispatch` → `dispatch`. Keep `crypto` |

## Adding a test

Choose the target by the behavior under test. For example, put a Hire request
in `hire`, a Hire event payload in `events` and a service-independent retry
rule in `transport`. Add a new file under `tests/<target>_cases/` when needed
and declare it in that directory's `mod.rs`. Import shared fixtures from
`crate::common` when the target declares `mod common;`.

Tests in one binary can run concurrently in the same process under
`cargo test`. Keep independent global tracing subscribers in separate binaries.
Preserve dedicated entry points for subprocess tests, reference checks and
opt-in live tests.
