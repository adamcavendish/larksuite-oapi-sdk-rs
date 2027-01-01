# Spark app source export

`client.spark().app.export` streams `POST /open-apis/spark/v1/apps/export`.
It requires an explicit user or tenant token with `spark:app:read`. This is app source
export, not Spark storage-file download.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::v1::ExportAppLocator;

# async fn example(client: &LarkClient, user_token: String) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let mut export = client.spark().app
    .export(ExportAppLocator::AppId("app-id"), &option)
    .await?;
// Alternatively: ExportAppLocator::MetaToken("meta-token").
// The enum sends exactly one locator in the JSON body.
while let Some(chunk) = export.body.next_chunk().await? {
    // Forward each chunk to your own file, object store or HTTP response.
    // Do not collect all chunks if bounded archive memory is important.
    let _ = chunk;
}
# Ok(())
# }
```

The response exposes HTTP metadata, an optional server-supplied filename and
content length, and a `DownloadBody`. Filename metadata is untrusted: the SDK
does not create paths or extract archives. Only 2xx responses explicitly marked
with one of these media types are accepted:

- `application/zip`
- `application/octet-stream`
- `application/x-zip-compressed`
- `binary/octet-stream`
- `application/force-download`

Matching is case-insensitive and ignores media-type parameters. The binary
aliases allow exports relabelled by gateways without accepting every non-JSON
response. Missing or unrecognized Content-Type values and text/JSON responses
(including structured `+json` types) are still rejected. This is a content-type
check, not ZIP integrity validation; a mislabeled body can still pass.

Export and subsequent `next_chunk` calls return `LarkError`. For a
non-archive response, the SDK checks up to 4 KiB for a complete error
envelope. A nonzero code produces `LarkError::Api`. For code `40901`,
publish the appropriate build before retrying. A missing, truncated or
malformed envelope produces `LarkError::InvalidSparkArchive` when the body
can be read. Use `status()`, `log_id()` and `api_code()` for diagnostics.

When migrating from `ExportAppError`, remove the `Request` wrapper and
replace inspection of `InvalidResponse` with those accessors. Errors no
longer contain response headers, server messages or raw body prefixes.
The successful archive stream still exposes its HTTP metadata.

The source snapshot depends on app type. The official CLI describes the
default branch's last commit (not uncommitted sandbox work) for source-backed
apps; artifact-hosted apps require a successfully published build. The SDK
does not publish, poll for builds, or retry business-level export failures.
Existing configured transport retries still apply; `.max_attempts(1)` on the
client selects one transport attempt.

Contract source: official Lark CLI commit `0493db0c`, in
`shortcuts/apps/apps_export.go` (request, archive/error handling and source
semantics). This CLI-derived endpoint is not in the pinned Go v3.12.0 catalog.
The additional binary aliases follow the compatibility cases in CLI commit
`2ca601ce`. Unlike that CLI revision, the SDK retains rejection of missing
Content-Type and HTTP 200 text errors instead of accepting all non-JSON bodies.
Mock tests verify the request and streaming contracts; live authorization,
app-type availability and exported content require separate platform testing.

## Spark storage management

`client.spark().app_storage` supports user-token access to Spark app storage:

- `list_files` and `get_file` read file metadata.
- `sign_file` creates a temporary download URL.
- `get_file_quota` returns the platform-reported usage and quota fields without
  SDK rounding or field projection.
- `pre_upload_file` obtains the platform upload URL and upload ID;
  `upload_file_callback` registers that upload using the ETag returned by the
  external upload.
- `batch_remove_files` sends a batch of remote paths. Its successful API
  envelope can still contain individual failures, so inspect `data.results`.

Storage management requires a real Spark app ID. This differs from source
export, which can also use a meta token.

The SDK deliberately leaves the external upload transfer under caller control:
perform the PUT only to the returned presigned URL, capture its ETag, and do not
forward Lark authorization headers to that URL. It does not read local files,
choose a file name, retry destructive operations, or flatten batch results.

## Spark database quota

`client.spark().app.get_db_quota` reads
`GET /open-apis/spark/v1/apps/{app_id}/db/quota`. It requires an explicit,
nonempty user access token with `spark:app:read`; tenant credentials are not a
substitute. This reports database usage and table/view counts, not the
file-storage quota returned by `app_storage.get_file_quota`.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::spark::v1::GetDbQuotaQuery;

# async fn example(client: &LarkClient, user_token: String) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token),
    ..Default::default()
};
let quota = client.spark().app
    .get_db_quota(&GetDbQuotaQuery::new("app_id").env("online"), &option)
    .await?;
// Inspect quota.data for the platform's unmodified quota and usage fields.
let _ = quota;
# Ok(())
# }
```

Use `.env("dev")` or `.env("online")` to select an environment explicitly.
Without `.env(...)`, the query parameter is omitted: the platform selects
`dev` for multi-environment apps and `online` for single-environment apps.
The SDK does not choose an environment locally. Responses retain zero or
missing quota values, unrounded usage percentages, and unknown fields rather
than applying the CLI's display projection.

Contract source: official Lark CLI commit `32d19889`, in
`shortcuts/apps/apps_db_quota_get.go` and `shortcuts/apps/db_common.go`.
The endpoint was introduced in `75926f97`; `1a9f6378` made environment
selection optional. Mock tests cover the wire contract, not live platform
authorization or availability. For environment creation and recovery, see the
[Spark database guide](spark-apps.md#create-a-development-database-and-preview-recovery).

## Spark app releases

`client.spark().app` exposes the user-token release lifecycle through
`/open-apis/spark/v1/apps/{app_id}/releases`.

- `create_release` submits a release request once with an optional branch and
  reason. Check release history if the result is unclear before submitting again.
- `get_release` reads one release into `AppReleaseDetail`, including the
  workflow node, approval URL, and failure logs when the platform supplies them.
- `list_releases` returns paginated release records. Use
  `ListAppReleaseQuery::new().status("finished")` for server-side filtering.
  The CLI also documents `publishing` and `failed` filters.

`AppReleaseDetail::is_waiting_for_approval()` returns true when the release
status is `pending` or `publishing` and the approval node reports `PENDING`.
Use `online_url` as the published URL once the release status is `finished`.
The application owns polling and any decision to resubmit a release.
External review systems can [report progress or decide a pending node](spark-apps.md#report-an-external-release-decision)
through `update_release` with a tenant token.

When upgrading from 0.3.13, read fields such as `detail.status` and
`detail.current_node_info` from `get_release(...).await?.data`. Access the
original JSON, including unknown fields, through `response.api_resp.raw_body`.
