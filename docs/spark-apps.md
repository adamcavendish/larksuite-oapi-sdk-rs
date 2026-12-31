# Spark apps

The [typed Spark methods](typed-service-operations.md#sparkv1) accept
named request models and return decoded data. They coexist with the
JSON and multipart methods. The storage download continues to return bytes
through `download_by_query`.

`client.spark().app.list_with_query` filters apps visible to the caller.
Supply an explicit user or tenant access token with `spark:app:read`.
`ListAppQuery` combines `owner_id`, `keyword`, `ownership`, `app_type`,
`page_size`, and `page_token` in one server-side query.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::v1::ListAppQuery;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn example(client: &LarkClient, user_token: String) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let query = ListAppQuery::new()
    .owner_id("ou_owner")
    .keyword("Approval")
    .ownership("all")
    .app_type("full_stack")
    .page_size(20);
let response = client.spark().app.list_with_query(&query, &option).await?;
// Inspect response.data for items, has_more, and page_token.
// Keep the same filters when requesting the next page.
# let _ = response;
# Ok(())
# }
```

An omitted owner leaves the server's visibility scope unchanged. An explicit
owner is trimmed, then rejected locally if blank or lacking the `ou_` prefix;
invalid input never silently removes the owner filter. `owner_id` further
narrows the visible apps independently of `ownership`.

Known ownership values are `all`, `mine`, and `shared`; known app types are
`html`, `frontend`, and `full_stack`. These filters use strings so future server
values can pass through. Omitted filters and pagination settings use the server's
defaults. Responses retain all fields, including `icon_url`, `created_at`, and
unknown fields. Empty results are valid. The existing
`list(&SparkPageQuery, option)` remains available with its original behavior.

## Delete a selected app

`client.spark().app.delete` sends
`DELETE /open-apis/spark/v1/apps/{app_id}` once. It requires an explicit,
nonempty user token and a real app ID starting with `app_` (surrounding whitespace
is trimmed). Tenant or app tokens cannot substitute for the user token.

The official CLI declares `spark:app:read` and `spark:app:write` for its deletion
workflow, which includes a GET before DELETE. The minimum scope for a standalone
DELETE has not been independently verified here. This SDK method directly
deletes the supplied ID: callers select the target; the SDK performs no implicit
lookup, name check, or meta-token resolution. A preceding name check cannot
prevent a rename between the check and deletion, because the upstream API has
no name/version precondition.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn delete_selected_app(
#     client: &LarkClient, user_token: String, selected_app_id: &str,
# ) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let deletion = client.spark().app.delete(selected_app_id, &option).await?;
// Inspect deletion.data: only in_trash=true confirms recoverability.
# let _ = deletion;
# Ok(())
# }
```

The open JSON response preserves these distinct outcomes:

- `in_trash=true`: moved to Trash, recoverable within the platform's retention period.
- `in_trash=false`: permanently deleted according to the upstream contract.
- Missing `in_trash`: deletion succeeded without a recovery indication. This is
  a normal success; do not infer recoverability or retry because the field is absent.

Deletion takes effect asynchronously: a read immediately after success may still
find the app. That does not establish failure or justify another DELETE.
Timeouts and connection failures leave the result unknown. The SDK sends once
even if client retries are configured, and preserves platform errors (including
40300/40400 and their gateway-prefixed variants) as `LarkError::Api` rather than
turning them into success or a permission hint.

Contract sources: official larksuite/cli main commits
[`76f7e7eb`](https://github.com/larksuite/cli/commit/76f7e7eb)
(`shortcuts/apps/apps_delete.go` and its reference documentation) and
[`46c434f5`](https://github.com/larksuite/cli/commit/46c434f5)
(`shortcuts/apps/apps_list.go`).

## Diagnostics for sensitive endpoints

The SDK omits request and response bodies from debug logs for roles, collaborators,
automation triggers, table transfers, environment variables, OpenAPI keys, the runtime cache,
logs, traces, metrics, analytics and source map lookups. Errors use fixed summaries
and retain available platform codes
and diagnostic IDs. Routing a request through a platform URL resolver
preserves these protections.

Successful log, trace, metric, analytics and source map queries return the original data and
response bytes. Avoid logging those results, including their `Debug` output.
The typed collaborator, trigger and OpenAPI key methods redact results as
described below. A successful `raw_request` or `raw_request_typed` still
returns the original response bytes for all of these endpoints.

## Read application roles

Use `client.spark().role` to look up roles within a Spark app. These four
reads require a user token with `spark:app:read`. Supply the Spark app ID
(`app_...`). Use `client.spark().collaborator` separately for direct
collaborators and their access to the app.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{ListRolesQuery, RoleMemberFilter};

# async fn example(client: &LarkClient, user: &RequestOption) -> Result<(), LarkError> {
let roles = client.spark().role;
let app = "app_example";
let query = ListRolesQuery::new(app).limit(50);
let page = roles.list(&query, user).await?;
if let Some(offset) = page.next_offset {
    let next = roles.list(&query.offset(offset), user).await?;
}
if let Some(first) = page.items.first() {
    let detail = roles.get(app, &first.role_id, user).await?;
    let members = roles.list_members(app, &detail.role_id, RoleMemberFilter::All, user).await?;
}
let matches = roles.list_for_user(app, "ou_example", user).await?;
# Ok(())
# }
```

`list` requests one page with `limit` (1–100, default 20) and `offset`
(default 0). When `has_more` is true, `next_offset` advances by the requested
limit. Some servers ignore the `name` filter. For an exact lookup, compare
names across pages and check for a unique match before using a role ID.
`list_for_user` sends a read-only POST with the user's open ID in
`target_user_id`. It returns all matches from that response.

`list_members` returns user, department and chat IDs. `All` requests all
three groups. `User`, `Department` and `Chat` request just one group.
An unrequested group is `None`. An empty array or an empty `data` object
means `Some(vec![])` for the requested groups. Missing or malformed
requested groups in a nonempty object produce an error.

Choose `ChatWithFallback` only if the caller may read the full membership.
If an HTTP 2xx or 400 response rejects the chat filter with code `3344040`,
`400004040` or code `2` mentioning `member_type`, this mode allows one additional
unfiltered lookup and returns only chats. `Chat` returns the original error.
These rules follow the official CLI's [role requests](https://github.com/larksuite/cli/pull/1881).
Results contain identifiers and role names. Avoid logging them.

## Manage roles and membership

The five writes on `client.spark().role` require a user token with
`spark:app:write`. Each method sends one request without automatic retries,
redirects or follow-up reads. After a timeout or an unexpected response,
check the role or membership before submitting another change.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::{CreateRole, RoleMemberBatch, UpdateRole};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn example(client: &LarkClient, user: &RequestOption) -> Result<(), LarkError> {
let roles = client.spark().role;
let app = "app_example";
let new_role = CreateRole::new("Reviewer").description("Reviews incoming requests");
let created = roles.create(app, &new_role, user).await?;
let id = &created.role_id;
let batch = RoleMemberBatch::new().users(&["ou_reviewer"]).departments(&["od-team"]);
let receipt = roles.add_members(app, id, &batch, user).await?;
let changes = UpdateRole::new().name("Request reviewer");
roles.update(app, id, &changes, user).await?;
# Ok(())
# }
```

Use `CreateRole::role_id` to supply your own ID. Otherwise Spark assigns one.
An update must set a name, a description or both. Omitting the description
leaves it unchanged. Passing `.description("")` clears it. Create and update
can return only the role ID. Use `get` if you need the complete role.

To remove specific members, pass `RemoveRoleMembers::Selected(batch)` to
`remove_members`. Both additions and selective removals accept 1–100 IDs
in total across users (`ou_`), departments (`od-`) and chats (`oc_`).
The SDK validates the whole batch before sending it and never splits it.

Membership writes return `None` when Spark omits or nulls `data`. In a
receipt, `members` contains only the groups Spark returned. Even `data: {}`
leaves all groups unknown. Check `metadata` for additional fields such as
`audit_id`. To verify the resulting membership, call `list_members` with
`RoleMemberFilter::All` and the read scope.

Confirm the target app, role and membership before either destructive action.
`RemoveRoleMembers::All` clears every group and keeps the role.
`delete` permanently removes the role. A successful deletion can return
an empty data object. A nonempty object must confirm the requested role ID
and `deleted: true`. A failed lookup alone cannot establish that a deletion
succeeded.

## List environment variables

Use `client.spark().env_var.list` with a user token and `spark:app:read`.
The default query returns development environment metadata. Select
`SparkEnvironment::Online` for the published app.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{ListEnvVarsQuery, SparkEnvironment};

# async fn example(client: &LarkClient, token: String) -> Result<(), LarkError> {
let option = RequestOption { user_access_token: Some(token), ..Default::default() };
let vars = client.spark().env_var;
let query = ListEnvVarsQuery::new("app_x");
let metadata = vars.list(&query, &option).await?;
assert!(metadata.items.iter().all(|item| item.value().is_none()));

let online = query.env(SparkEnvironment::Online).include_values();
let page = vars.list(&online, &option).await?;
let endpoint = page.items.iter()
    .find(|item| item.key == "SERVICE_URL")
    .and_then(|item| item.value());
# let _ = endpoint;
# Ok(())
# }
```

Spark can send secrets in either mode. As in the [official CLI](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/apps/apps_env.go#L56-L69),
the request body contains only `env` and `scene` (2). Calling
`include_values()` retains values locally for access through `value()`.
Typed results omit raw response bytes and exclude values from `Debug` and
serialization even with this option enabled. Treat explicitly accessed values
and successful raw API responses as sensitive.

Each call returns one page. The SDK preserves any `has_more` and `page_token`
fields without sending a follow-up request.

## Set or delete environment variables

The [official CLI guide](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/skills/lark-apps/references/lark-apps-env.md)
limits environment variables to expert mode apps. Writes require a user
token with `spark:app:write`. Choose `SparkEnvironment::Dev` or
`SparkEnvironment::Online` explicitly on every call. Confirm the target app,
environment and keys in your application before overwriting or deleting data.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::SparkEnvironment;
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn example(client: &LarkClient, token: String, endpoint: &str) -> Result<(), LarkError> {
let option = RequestOption { user_access_token: Some(token), ..Default::default() };
let vars = client.spark().env_var;
let env = SparkEnvironment::Dev;
let updated = vars.set("app_x", env, "SERVICE_URL", endpoint, &option).await?;
let removed = vars.delete("app_x", env, &["OLD_URL", "OLD_PORT"], &option).await?;
# let _ = (updated.action, removed.deleted_keys);
# Ok(())
# }
```

The SDK trims keys and checks them against the [CLI key rule](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/apps/apps_env.go#L310-L332)
(`[A-Za-z_][A-Za-z0-9_]*`). Values must contain 1–4096 UTF-8 bytes. The SDK
preserves whitespace in values. Delete validates the entire list and sends
each distinct key once, in first-seen order.

Each operation sends a single write without automatic retries or redirects.
If a timeout leaves the outcome uncertain, check the app before retrying.
The typed results expose only the server's optional `action` or
`deleted_keys`. An omitted list gives no confirmation of individual deletions.

## Read and invalidate the runtime cache

Use `client.spark().cache` with a user access token. Reading a key needs
`spark:app:read`. Deleting a key or clearing the cache needs `spark:app:write`.
These methods operate on application data. The SDK's access token cache is
separate.

Choose the environment explicitly for writes. When you omit `env` on a key
or pass `None` to `clear`, Spark selects the environment. The
[official CLI guide](https://github.com/larksuite/cli/blob/7f640c3ba298099fe0234e110da1b8eab00b5d79/skills/lark-apps/references/lark-apps-cache.md)
describes `dev` for multi-environment apps and `online` for single-environment
apps. The result's `env` field holds the environment reported by Spark.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{SparkCacheKey, SparkEnvironment};

# async fn inspect(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let cache = client.spark().cache;
let key = SparkCacheKey::new("app_id", "orders:summary").env(SparkEnvironment::Dev);
let entry = cache.get(&key, option).await?;
if entry.exists {
    let bytes = entry.value().map(str::len);
    println!("Value size in bytes {bytes:?}, remaining TTL in ms {:?}", entry.ttl_ms);
}
# Ok(())
# }
```

The SDK preserves nonblank keys exactly. A hit can contain an empty
string. `value()` returns the original string, including any embedded JSON.
A miss has `exists == false` and no value or TTL. A missing or invalid
`exists` field returns an error. Debug output and serialization omit the
value. Treat the value itself as private.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{SparkCacheKey, SparkEnvironment};

# async fn remove_one(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let key = SparkCacheKey::new("app_id", "orders:summary").env(SparkEnvironment::Dev);
let removed = client.spark().cache.delete(&key, option).await?;
match removed.deleted_key_count {
    Some(0) => println!("Key was absent or expired"),
    Some(n) => println!("Removed {n} entries"),
    None => println!("Spark did not report a count"),
}
# Ok(())
# }
```

To remove **all keys** in one environment, call
`cache.clear("app_id", Some(SparkEnvironment::Dev), option).await?` separately.
A read can retry the same request. Each write runs once without redirects
or retries because another process could repopulate the cache. After an
ambiguous failure, inspect the application state before trying again.

## Search online logs and traces

Use a user token with `spark:app:read` to investigate a running app. Both
searches accept Unix nanoseconds and send them as decimal strings. Spark
identifies the online environment as `runtime`. Each search reads one page
of up to 100 rows, with a default limit of 50.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{
    SparkLogLevel, SparkLogSearchQuery, SparkTraceSearchQuery,
};
# async fn example(client: &LarkClient, token: String) -> Result<(), LarkError> {
let option = RequestOption { user_access_token: Some(token), ..Default::default() };
let app = client.spark().app;
let logs = SparkLogSearchQuery::new("app_x")
    .levels(&[SparkLogLevel::Error])
    .keyword("timeout")
    .start_timestamp_ns(1_782_208_800_000_000_000)
    .page_size(20);
if let Some(page) = app.search_logs(&logs, &option).await?.data {
    if let Some(id) = page.items.iter().find_map(|entry| entry.trace_id.as_deref()) {
        let trace = app.get_trace("app_x", id, &option).await?;
        // Inspect trace.data and its spans here.
    }
    if let Some(cursor) = page.next_page_token() {
        let next = app.search_logs(&logs.page_token(cursor), &option).await?;
    }
}

let traces = SparkTraceSearchQuery::new("app_x").root_span("gateway");
let matches = app.search_traces(&traces, &option).await?;
# Ok(())
# }
```

Use `log_ids(&["LOG1"]).page_size(1)` to look up a known log. Log reads
never make an extra stack-resolution request. Trace search can return
summaries or individual spans. Rows stay in server order, including
multiple spans for the same trace ID. Attributes retain their original
JSON objects or key/value lists.

The request and response formats follow the official CLI's
[log and trace shortcuts](https://github.com/larksuite/cli/commit/75926f97).

## Query runtime metrics

Use `client.spark().app.query_metrics` with a user token that has
`spark:app:read`. Supply an explicit time range in **Unix seconds**.
The SDK sends decimal strings to `query_metrics_data` and omits environment
fields. The endpoint queries the online app.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{SparkMetric, SparkMetricInterval, SparkMetricsQuery};

# async fn example(client: &LarkClient, token: String) -> Result<(), LarkError> {
let option = RequestOption { user_access_token: Some(token), ..Default::default() };
let query = SparkMetricsQuery::new(
    "app_x",
    &[SparkMetric::RequestCount, SparkMetric::RequestErrorCount],
    1_782_208_800,
    1_782_212_400,
)
.pages(&["/orders"])
.apis(&["/api/orders"])
.down_sample(SparkMetricInterval::Minute);

if let Some(data) = client.spark().app.query_metrics(&query, &option).await?.data {
    for series in &data.series {
        let name = series.metric_name.as_deref();
        let samples = &series.points;
    }
    for point in &data.points {
        let readings = (point.timestamp, &point.dimensions, &point.values);
    }
}
# Ok(())
# }
```

For latency use `LatencyP50` and `LatencyP99`. For resource usage use
`CpuUsage` or `MemoryUsage`. If you omit `down_sample`, the SDK follows
the [official CLI](https://github.com/larksuite/cli/blob/75926f97/shortcuts/apps/apps_metrics.go)
and selects one minute for ranges up to six hours, one hour through seven
days, and one day for longer ranges.

Spark can return nested series or flat points. Match series by name when
available. Flat points may contain a single `value`, a map or list in
`values`, or inline readings in `extra`. The SDK preserves dimensions
and leaves gaps unfilled, so an absent error count stays distinct from a
measured zero. Platform error `400002655` indicates a missing app container.

## Read usage and AI credits

Both reads accept user or tenant tokens. Use **Unix seconds** for
`SparkUsageRange`. The end must be greater than or equal to the start.
The [Go SDK models](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b49832e017650d922c8f6f36313bbba2885c/service/spark/v1/model.go)
represent overview counts and daily timestamps as decimal strings.
Credit amounts and change ratios can be fractional.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::SparkUsageRange;

# async fn usage(client: &LarkClient, id: &str, option: &RequestOption) -> Result<(), LarkError> {
let app = client.spark().app;
let range = SparkUsageRange::new(1717286400, 1717372800);
let overview = app.analytics_overview(id, range, option).await?;
let users = overview.data.and_then(|d| d.active_users);
let credits = app.credit_usage(id, range, option).await?;
let daily = credits.data.and_then(|d| d.points);
# let _ = (users, daily);
# Ok(())
# }
```

## Manage product availability

`app_available_scope` controls who can use Spark across the organization.
Use a user token. Check the current settings before changing them.
`AllowAll` and `DenyAll` affect everyone. For `AllowPart` and `DenyPart`,
the SDK preserves the difference between omitted ID lists and explicit
empty lists. An update sends one PUT. After an uncertain outcome, read
the effective scope again before deciding whether to resubmit.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{AvailableScopeMode, AvailableScopeUpdate};

# async fn availability(client: &LarkClient, user: &RequestOption, approved_users: Vec<String>) -> Result<(), LarkError> {
let scope = client.spark().app_available_scope;
let current = scope.get(user).await?;
# let _ = current;
// Send only after confirming the full intended product-wide policy.
let policy = AvailableScopeUpdate::new(AvailableScopeMode::AllowPart)
    .user_ids(approved_users);
scope.update(&policy, user).await?;
# Ok(())
# }
```

## Report an external release decision

After authenticating a release webhook, take the app, release and
`data.node_task_id` from that delivery. Identify the exact pending task
even when a release stage runs again. Use a **tenant token** for
`app.update_release`. A result-only update records review progress and
keeps the node pending. A subsequent result overwrites the previous one.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{ReleaseNodeResult, ReleaseNodeUpdate};

# async fn progress(client: &LarkClient, app_id: &str, release_id: &str, task: &str, tenant: &RequestOption) -> Result<(), LarkError> {
let result = ReleaseNodeResult::new()
    .approval_url("https://review.example/tickets/42")
    .message("Review in progress");
let update = ReleaseNodeUpdate::new(task).result(result);
let node = client.spark().app.update_release(app_id, release_id, &update, tenant).await?;
let status = node.data.and_then(|d| d.node_status);
# let _ = status;
# Ok(())
# }
```

For a decision, set `.action(ReleaseAction::Approve)`, `Reject` or `Cancel`.
The SDK sends once. A node status covers only that task. Check the
[release lifecycle](spark-app-export.md#spark-app-releases) for publication
status or to reconcile an ambiguous outcome.

## Query app analytics

Use `client.spark().app.query_analytics` with an explicit user or tenant token that has
`spark:app:read`. Supply the online app ID and an explicit time range in
**Unix nanoseconds**. The SDK sends decimal strings to `query_analytics_data`.
The separate [runtime metrics](#query-runtime-metrics) endpoint uses seconds.

To count mobile visits to one page by week, select `PageView` and set both
optional filters.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{
    SparkAnalyticsDevice, SparkAnalyticsGranularity, SparkAnalyticsMetric, SparkAnalyticsQuery,
};

# async fn example(client: &LarkClient, token: String) -> Result<(), LarkError> {
let option = RequestOption { user_access_token: Some(token), ..Default::default() };
let query = SparkAnalyticsQuery::new(
    "app_x",
    &[SparkAnalyticsMetric::PageView],
    1_782_208_800_000_000_000,
    1_784_628_000_000_000_000,
)
.page("/orders")
.device_type(SparkAnalyticsDevice::Mobile)
.granularity(SparkAnalyticsGranularity::Week);

if let Some(data) = client.spark().app.query_analytics(&query, &option).await?.data {
    for series in &data.series {
        let metric = series.metric_type.as_deref();
        for point in &series.points {
            let sample = (point.timestamp_ns, &point.value);
        }
    }
    for point in &data.points {
        let readings = (point.timestamp_ns, &point.values);
    }
}
# Ok(())
# }
```

For user counts, select `ActiveUser`, `NewUser` or `TotalUser` individually
or together. Aggregation defaults to `Day` and also supports `Week` and
`Month`. Omit the page and device filters to query the entire app.

Match series by `metric_type` when available. Spark may also return flat
points with named or positional readings. The SDK keeps server order,
dimensions and gaps. It sends `need_pack_lack_point: false` and leaves
missing readings unfilled. See the [official CLI request](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/shortcuts/apps/apps_analytics.go#L86-L119).

## Resolve JavaScript stack traces

Call `client.spark().app.resolve_stack_trace` with a user token that has
`spark:app:read`. Supply the commit ID and source map prefix for the build
that produced the error. For a log with `release_commit_id` and no prefix,
the official CLI uses `client/assets/`. Pass that prefix explicitly if it
matches your build. Use `.tenant_id(id)` when the log includes a tenant ID.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{SparkResolveStackTraceRequest, SparkStackFrame};

# async fn example(client: &LarkClient, token: String, commit_id: &str) -> Result<(), LarkError> {
let option = RequestOption { user_access_token: Some(token), ..Default::default() };
let frames = [
    SparkStackFrame::new("main.js", 3348, 540585).function("render"),
    SparkStackFrame::new("chunk.js", 9, 88),
];
let request = SparkResolveStackTraceRequest::new("app_x", commit_id, "client/assets/", &frames);
let response = client.spark().app.resolve_stack_trace(&request, &option).await?;
if let Some(stack) = response.data {
    for frame in stack.frames {
        if let (Some(file), Some(line), Some(column)) = (frame.file_name, frame.line, frame.column) {
            let location = format!("{file}:{line}:{column}");
            // Display the location only in a private debugging view.
        }
    }
}
# Ok(())
# }
```

Pass at least one generated frame with one-based line and column numbers.
The SDK sends the bundle file name without the URL path, query or fragment.
It preserves returned source paths and frame order. A failed lookup leaves
the original log available to the caller.

## Read automation triggers

Use `client.spark().automation.list` and `.get` with a user access token that
has `spark:app:read`. The list returns one page. Pass `page_token` back unchanged
with the same filter when `has_more` is true. Get a trigger by its name.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::v1::{
    AutomationTriggerType, ListAutomationTriggersQuery,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn read_triggers(client: &LarkClient, app_id: &str, user_token: String) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let spark = client.spark();
let query = ListAutomationTriggersQuery::new(app_id)
    .trigger_type(AutomationTriggerType::Webhook)
    .page_size(20);
let page = spark.automation.list(&query, &option).await?;
if let Some(trigger) = page.items.first() {
    let _detail = spark.automation.get(app_id, &trigger.name, &option).await?;
}
if page.has_more && let Some(cursor) = page.page_token.as_deref() {
    let _next = spark.automation.list(&query.page_token(cursor), &option).await?;
}
# Ok(())
# }
```

For webhook triggers, `token_enabled` reports whether bearer-token checks are
enabled. Bearer tokens are excluded from these results. Use `preview_url()` and
`runtime_url()` on the trigger condition to access invocation URLs explicitly.
The SDK omits these URLs from debug output and serialization.

[Official CLI automation trigger contract](https://github.com/larksuite/cli/pull/1886)

## Manage automation triggers

Use `client.spark().automation` with an explicit user token and
`spark:app:write`. Each write sends once without redirects or retries.
All trigger operations, including reads, reject an `Authorization` override
or file download mode. The SDK does not publish application code, invoke
callbacks or enable a trigger as a follow-up to creation.

### Create and update a configuration

A trigger name must match the application's handler name. Names allow
up to 100 characters and descriptions up to 50. Creation omits the status
by default, so Spark creates a disabled trigger. Use `.enabled(true)`
only when the handler is ready to run.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::{
    AutomationCondition, CreateAutomationTriggerRequest, UpdateAutomationTriggerRequest,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn configure(client: &LarkClient, app_id: &str, user_token: String) -> Result<(), LarkError> {
let option = RequestOption { user_access_token: Some(user_token), ..Default::default() };
let automation = client.spark().automation;
let condition = AutomationCondition::cron("0 9 * * *", "Asia/Shanghai")?;
let request = CreateAutomationTriggerRequest::new(app_id, "daily_report", condition);
let created = automation.create(&request, &option).await?;
let change = UpdateAutomationTriggerRequest::new(app_id, &created.name)
    .description("Send the daily report");
let updated = automation.update(&change, &option).await?;
# let _ = updated;
# Ok(())
# }
```

Supply a single condition when creating a trigger. An update sends only
the supplied description or condition, or both. Use the existing trigger
type. Spark may return only a name, so use `get` for a full readback.

| Condition | Inputs |
| --- | --- |
| `cron` | Five fields and an explicit IANA timezone. Use a single minute, two minutes exactly 30 apart, or `*/30`. Spark validates the other fields and timezone. |
| `record_change` | Table name, `AutomationRecordEvent` and field IDs. An empty slice omits the field filter. |
| `webhook` | IPv4 or IPv6 addresses or CIDR blocks. An empty slice allows all source IPs. |
| `feishu_approval` | `AutomationApprovalEvent::Instance` or `Task`, one or more matching statuses and an optional approval code. Passing `None` matches every approval definition. |

Use `enable(app_id, name, option)` or `disable(app_id, name, option)` to
change only the trigger status. Both return Spark's `success` flag.
Configuration success does not verify handler execution or event delivery.

### Manage webhook credentials

Bearer authentication is independent of trigger status. Enabling it
issues a token. Store it securely before configuring senders.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::IssuedWebhookToken;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn secure(client: &LarkClient, app_id: &str, option: &RequestOption) -> Result<IssuedWebhookToken, LarkError> {
let issued = client.spark().automation
    .enable_webhook_token(app_id, "inbound", option).await?;
# Ok(issued)
# }
```

- `enable_webhook_token` and `reset_webhook_token` expose the bearer token
  through `token()`. Rotation immediately invalidates the previous token.
  Trigger reads cannot recover the token.
- `disable_webhook_token` removes the bearer check. If the IP list is also
  empty, anyone with the URL can send callbacks.
- `reset_webhook_url` requires `AutomationWebhookEnvironment::Preview` or
  `Runtime`. It invalidates the old URL for that environment and exposes
  the replacement through `url()`.

Debug output and serialization omit issued credentials. Successful raw
responses can contain secrets. After a timeout, check the trigger state
before deciding whether to rotate again.

See the official CLI [condition builders](https://github.com/larksuite/cli/blob/7f640c3b/shortcuts/apps/automation_common.go)
and [webhook operations](https://github.com/larksuite/cli/blob/7f640c3b/shortcuts/apps/apps_automation_webhook.go).

## Read OpenAPI key metadata

Use `client.spark().openapi_key.list` and `.get` to read the keys of a Spark
app with an explicit user token and `spark:app:read`. The list uses the
platform's `limit` and `offset` parameters. Omit either to use the server
default for that field.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::v1::ListOpenApiKeysQuery;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn read_keys(client: &LarkClient, app_id: &str, user_token: String) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let spark = client.spark();
let query = ListOpenApiKeysQuery::new(app_id).limit(20).offset(0);
let keys = spark.openapi_key.list(&query, &option).await?;
if let Some(key) = keys.first() {
    let detail = spark.openapi_key.get(app_id, &key.api_key_id, &option).await?;
    println!("{} ({})", detail.name, detail.key_preview);
}
# Ok(())
# }
```

Both methods return typed metadata and a masked `key_preview`. A key longer
than four characters yields `****` followed by its last four characters.
Missing keys and shorter keys yield `****`. Raw bodies from these endpoints
are omitted from the public results and debug logs. The SDK keeps platform
error codes and available diagnostic IDs with a fixed error summary.

Contract source: [official CLI OpenAPI key reads](https://github.com/larksuite/cli/pull/1596).

## Manage OpenAPI keys

Use `client.spark().openapi_key` with a user token and `spark:app:write`.
All key operations, including reads, reject an `Authorization` override
or `file_download`. Writes are single attempts without redirects or
automatic retries. Check the current key list after a timeout before
deciding whether to submit another write.

### Issue a scoped key

Use method and path pairs from the application's `docs/openapi.json`.
`OpenApiKeyScope::routes` sends `allow_all: false` and the supplied list.
`OpenApiKeyScope::all()` explicitly grants every application route.
Omitting the scope leaves the default to Spark. Set `allow_preview(false)`
to deny preview access explicitly.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::{
    CreateOpenApiKeyRequest, IssuedOpenApiKey, OpenApiKeyRoute, OpenApiKeyScope,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn issue(client: &LarkClient, app_id: &str, user_token: String) -> Result<IssuedOpenApiKey, LarkError> {
let option = RequestOption { user_access_token: Some(user_token), ..Default::default() };
let routes = [OpenApiKeyRoute::new("GET", "/openapi/orders")?];
let request = CreateOpenApiKeyRequest::new(app_id, "orders-reader")
    .scope(OpenApiKeyScope::routes(&routes))
    .allow_preview(false);
let issued = client.spark().openapi_key.create(&request, &option).await?;
# Ok(issued)
# }
```

Only `create` and `reset` return an `IssuedOpenApiKey`. Copy the secret
from `issued.api_key()` directly into secure storage. The SDK never
persists it. Debug output and serialization omit the secret. Subsequent
`get` and `list` calls cannot recover it. Treat successful raw responses
as sensitive.

### Change permissions, rotate or revoke

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::UpdateOpenApiKeyRequest;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn restrict(client: &LarkClient, app_id: &str, key_id: &str, option: &RequestOption) -> Result<(), LarkError> {
let change = UpdateOpenApiKeyRequest::new(app_id, key_id).allow_preview(false);
let metadata = client.spark().openapi_key.update(&change, option).await?;
# let _ = metadata;
# Ok(())
# }
```

- `update` sends only the supplied name, route scope and preview setting.
  It requires at least one change and never sends a status.
- `disable` suspends access and `enable` restores it. Both change only
  the status. Like `update`, they return masked metadata.
- `reset(app_id, key_id, option)` rotates the secret immediately, invalidating
  the previous credential while preserving the key's configuration.
- `delete(app_id, key_id, option)` permanently removes the key. Prefer
  `disable` when access may need to be restored.

See the [official CLI key management guide](https://github.com/larksuite/cli/blob/7f640c3ba298099fe0234e110da1b8eab00b5d79/skills/lark-apps/references/lark-apps-openapi-key.md)
and [scope validation](https://github.com/larksuite/cli/blob/7f640c3ba298099fe0234e110da1b8eab00b5d79/shortcuts/apps/apps_openapi_key_common.go).

## Read app collaborators and policy

Use `client.spark().collaborator.list` to read an app's direct collaborators
and `.get_settings` to inspect its collaborator policy. Both calls use a
user access token with `spark:app:read`. The list has optional role and member
type filters and returns all matching collaborators in one response.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::v1::{CollaboratorRole, ListCollaboratorsQuery};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn read_collaborators(client: &LarkClient, app_id: &str, user_token: String) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let spark = client.spark();
let query = ListCollaboratorsQuery::new(app_id).role(CollaboratorRole::Edit);
let collaborators = spark.collaborator.list(&query, &option).await?;
let settings = spark.collaborator.get_settings(app_id, &option).await?;
# let _ = (collaborators, settings);
# Ok(())
# }
```

Each collaborator carries a typed user, department, or chat external ID.
The policy fields are optional and reflect what Spark reports for the app.
Raw response bodies and internal metadata such as `meta_token` are omitted
from results, errors, and debug logs. Errors retain available platform codes
and diagnostic IDs.

[Official CLI collaborator contract](https://github.com/larksuite/cli/pull/2230)

## Manage app collaborators and policy

Call `client.spark().collaborator.add`, `.update`, or `.remove` to change a
direct collaborator's access. Use `.update_settings` to patch selected policy
fields. These calls require a user access token with `spark:app:write`.

```rust,no_run
use larksuite_oapi_sdk_rs::service::spark::v1::{
    CollaboratorCommentBy, CollaboratorIdentity, CollaboratorRole, CollaboratorSettingsPatch,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn manage_collaborators(client: &LarkClient, app_id: &str, open_id: String, user_token: String) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let spark = client.spark();
let member = CollaboratorIdentity::User(open_id);
let added = spark.collaborator.add(app_id, &member, CollaboratorRole::Edit, Some(false), &option).await?;

let mut patch = CollaboratorSettingsPatch::default();
patch.comment_by = Some(CollaboratorCommentBy::Editor);
let updated = spark.collaborator.update_settings(app_id, &patch, &option).await?;
# let _ = (added, updated);
# Ok(())
# }
```

Pass `None` for `need_notification` to use Spark's default. The settings patch
sends only fields set by the caller. `external_invite` follows `external_access`,
and `copy_download_by` is read-only. Each write sends a single request. If a
timeout or invalid response leaves the outcome unclear, read back the member
with `list` or the policy with `get_settings` before attempting another write.

## Read Feishu/Lark app bindings

Use `client.spark().lark_integration.list` to find visible self-built
Feishu/Lark apps that can be bound to a Spark app. Use `.get` to read the
development and published bindings for a Spark `app_...` ID. Both calls
require a user access token with `spark:app:read`.

```rust,no_run
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::spark::ListBindableLarkAppsQuery;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn read_bindings(client: &LarkClient, app_id: &str, user_token: String) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let spark = client.spark();
let query = ListBindableLarkAppsQuery::new()
    .keyword("Reports")
    .page(PageQuery::new().page_size(15));
let first = spark.lark_integration.list(&query, &option).await?;
if let Some(page) = first.data
    && page.has_more
    && let Some(token) = page.page_token.as_deref()
{
    let query = query.page(query.page.page_token(token));
    let next = spark.lark_integration.list(&query, &option).await?;
    # let _ = next;
}
let binding = spark.lark_integration.get(app_id, &option).await?;
# let _ = binding;
# Ok(())
# }
```

The list returns one page at a time. Pass the response cursor back unchanged.
Treat a missing environment binding with incomplete status flags as unknown.
When both `consistent` and `has_unpublished_change` are present, an absent
environment binding indicates that the environment is unbound.
`has_unpublished_change: true` indicates a development change awaiting a Spark
release. A false `secret_valid` can also mean the platform could not check the
credential. An empty `audit_status` indicates no audit status, while a missing
or unfamiliar value leaves audit status unknown.

Platform errors retain the error code and available log ID even when their
payload differs from the success response.

## Change the development binding

Use `client.spark().lark_integration.bind(app_id, lark_app_id, &option)`
to bind a Feishu/Lark app to `dev`, and `.unbind(app_id, &option)` to remove
that binding. Both methods require a user access token with `spark:app:write`.
The Spark app ID starts with `app_`. Pass the target's `cli_...` client ID
from the bindable-app list to `bind`.

Replace an existing binding by explicitly calling `unbind` and then `bind`
with the new client ID. Each call sends one request and disables redirects
and automatic replay. If a call times out or its outcome is unclear, use
`get` to verify the current development binding before issuing another
write. `get` requires the read scope.

Binding changes reach `online` on a subsequent Spark release. Verify runtime
refresh separately when needed, since a successful write or a matching
readback confirms configuration state only.

[Official CLI binding contract](https://github.com/larksuite/cli/pull/2943)

## Create a development database and preview recovery

Use `client.spark().app` with an explicit user token and `spark:app:write`,
including for recovery previews. The SDK sends each submission once, without
retries or redirects. Status reads follow the GET retry policy. Each read
returns one snapshot. Callers decide when to poll and when to stop.

### Create a development environment

`create_db_dev_environment(app_id, sync_data, option)` **irreversibly splits**
a single database into development and online databases. Pass `false` to
skip copying online data or `true` to populate development with online rows.
Only `sync_data` goes on the wire. This operation always creates development.
A missing `data_synced` field means Spark did not report the copy result.

### Preview a point-in-time restore

Use a fixed RFC 3339 timestamp with an explicit offset and whole-second
precision. The SDK normalizes it to UTC. Spark determines whether the point
is still recoverable. The CLI describes a window of up to seven days,
limited by the last migration.

Choose an environment explicitly and use it for every call. If omitted,
Spark chooses development for multi-environment apps and **online** for
single-environment apps.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{DbRecoveryRequest, SparkEnvironment};

# async fn preview(client: &LarkClient, app_id: &str, user_token: String, target: &str) -> Result<(), LarkError> {
let option = RequestOption { user_access_token: Some(user_token), ..Default::default() };
let app = client.spark().app;
let env = SparkEnvironment::Dev;
let request = DbRecoveryRequest::new(app_id, target)?.env(env);
let receipt = app.preview_db_recovery(&request, &option).await?;
let preview = app.get_db_recovery_preview_status(
    app_id, &receipt.preview_request_id, Some(env), &option,
).await?;
if preview.preview_status == "success" {
    if let Some(changes) = &preview.changes {
        println!("{} change entries", changes.len());
    }
}
# Ok(())
# }
```

The preview preserves separate schema and row changes for the same table,
including zero counts. Missing estimates stay absent. A failed preview can
include private details in `error_message`.

### Apply a reviewed recovery point

`apply_db_recovery(&request, &option)` **overwrites current data irreversibly**.
Reuse the reviewed request. Spark accepts a timestamp and environment,
without a preview ID. The SDK never applies a preview automatically.

If the result is `no_changes`, stop. For a running restore, call
`get_db_recovery_apply_status(app_id, Some(env), &option)` separately.
This status belongs to the environment, so avoid concurrent restores.
Inspect `status` for completion or failure and treat `error_message` as private.
After a submission timeout, check the environment before submitting again.

See the official CLI contracts for [environment creation](https://github.com/larksuite/cli/blob/7f640c3b/shortcuts/apps/apps_db_env_create.go)
and [database recovery](https://github.com/larksuite/cli/blob/7f640c3b/shortcuts/apps/apps_db_recovery.go).

## Export and import table data

Use `client.spark().app_table` with a user access token. Choose
`SparkEnvironment::Dev` or `SparkEnvironment::Online` explicitly when the
target matters. If you omit the environment, Spark chooses it and may write
to the published database. Both methods require the table name.

### Export rows

`export_data` requires `spark:app:read`. It requests CSV by default and
accepts JSON or SQL. The row limit is 1–5,000 and defaults to 5,000.
The SDK retries the same GET under the configured retry policy. It does
not fetch a separate row count or write a local file.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{
    SparkEnvironment, SparkTableExportFormat, SparkTableExportQuery,
};

# async fn export(client: &LarkClient, user_token: String) -> Result<Vec<u8>, LarkError> {
let option = RequestOption { user_access_token: Some(user_token), ..Default::default() };
let query = SparkTableExportQuery::new("app_id", "orders")
    .env(SparkEnvironment::Dev)
    .format(SparkTableExportFormat::Json)
    .limit(100);
let file = client.spark().app_table.export_data(&query, &option).await?;
Ok(file.data)
# }
```

The SDK buffers up to 1 MiB and accepts only HTTP 200. A top-level platform
error object with a nonzero code can arrive even with a file content type.
It returns as an API error. JSON arrays and raw file bytes are preserved.
Treat any returned filename as untrusted metadata. Avoid logging the
download or import response because it can contain private data.

### Import rows

`import_data` requires `spark:app:write`. Pass at most 1 MiB and a bare
CSV or JSON filename. Spark uses its extension to parse the bytes.
The SDK sends the table and optional environment in the query string,
and `file_name` and `file` in a multipart body. This write runs once
without redirects or retries. If the result is uncertain, check the
destination table before repeating it. A missing row count is unknown.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::{SparkEnvironment, SparkTableImportRequest};

# async fn import(client: &LarkClient, user_token: String) -> Result<Option<u64>, LarkError> {
let option = RequestOption { user_access_token: Some(user_token), ..Default::default() };
let data = b"id,quantity\n1,3\n".to_vec();
let request = SparkTableImportRequest::new("app_id", "orders", "rows.csv", data)
    .env(SparkEnvironment::Dev);
let response = client.spark().app_table.import_data(request, &option).await?;
Ok(response.data.and_then(|result| result.rows))
# }
```

The request shapes and size limits follow the official CLI's
[export](https://github.com/larksuite/cli/blob/7f640c3ba298099fe0234e110da1b8eab00b5d79/shortcuts/apps/apps_db_data_export.go#L23-L134)
and [import](https://github.com/larksuite/cli/blob/7f640c3ba298099fe0234e110da1b8eab00b5d79/shortcuts/apps/apps_db_data_import.go#L22-L139)
implementations.

## Execute SQL in a database environment

`execute_sql` requires a user access token with `spark:app:write`.
Set `env` to `dev` or `online` to select the target database. Omitted
environment and transaction options use the server defaults.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::v1::{SparkSqlRequest, SparkSqlStatements};
# async fn run(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let request = SparkSqlRequest::new("app_id", "SELECT 1")
    .env("dev")
    .transactional(true);
let response = client.spark().app.execute_sql(&request, option).await?;
if let Some(data) = response.data {
    if let Some(SparkSqlStatements::Structured(statements)) = data.statements()? {
        for statement in statements {
            println!("{}", statement.sql_type);
        }
    }
}
# Ok(())
# }
```

The SDK sends SQL once. A connection failure can leave the outcome unknown.
Verify the database state before submitting the same SQL again. The raw result
string is available in `data.result`. In a structured result, check for
`ERROR` entries even when the API accepted the request. With
`transactional(false)`, earlier statements may already have changed the database.

## Read database schema changes

Use `client.spark().app.list_ddl_changes` with a user access token that has
`spark:app:read`. Set `env` to `dev` or `online` to select a database, or omit it
to let Spark choose. The page size defaults to 20. Optional `since` and `until`
filters use RFC 3339 timestamps. An exact `change_id` lookup returns an empty
page when no change matches.

```rust,no_run
# use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::v1::SparkDdlChangeQuery;
# async fn run(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let app = client.spark().app;
let query = SparkDdlChangeQuery::new("app_id").env("dev").table("orders");
if let Some(page) = app.list_ddl_changes(&query, option).await?.data {
    for change in &page.items {
        println!("{:?} {:?}", change.changed_at, change.change_type);
    }
    if let Some(cursor) = page.next_page_token() {
        let next_query = query.page_token(cursor);
        let _next_page = app.list_ddl_changes(&next_query, option).await?;
    }
}
# Ok(())
# }
```

The response preserves the original DDL statement and distinguishes operator
identities from plain text. Transport debug logs omit the response body.

[Official CLI DDL history contract](https://github.com/larksuite/cli/pull/1596)
