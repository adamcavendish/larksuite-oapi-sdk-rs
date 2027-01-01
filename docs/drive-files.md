# Drive files and storage

## Moving from Wiki to Drive

**Moving a node out of Wiki changes inherited permissions.** The node
leaves the Wiki tree and the destination folder's permissions apply.
Confirm the destination before submitting the move. Use the Wiki
`node_token` even if you already have the underlying document's `obj_token`.

Choose `DriveDestination::Folder(token)` for a specific folder or
`DriveDestination::Root` for the calling user's or app's personal Drive root.
An empty folder token is invalid. Choosing the root sends an empty JSON object
and needs no separate lookup. When another operation requires an explicit
root token, call `client.drive().meta.root_folder(option)` and read
`data.token` with the same user or tenant identity.

Use `space:document:move` for submission and `wiki:space:read` for task
lookup. Save the returned task ID before checking progress. The task
response may omit that ID. Each read uses the task creator's identity.

```rust,no_run
use larksuite_oapi_sdk_rs::service::wiki::DriveDestination;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn submit(client: &LarkClient, node_token: &str, folder_token: &str, option: &RequestOption) -> Result<Option<String>, LarkError> {
let destination = DriveDestination::Folder(folder_token);
let submitted = client.wiki_v2().node.move_to_drive(node_token, destination, option).await?;
let task_id = submitted.data.map(|data| data.task_id);
# Ok(task_id)
# }

# async fn check(client: &LarkClient, task_id: &str, option: &RequestOption) -> Result<(), LarkError> {
let response = client.wiki_v2().task.get_move_to_drive(task_id, option).await?;
if let Some(data) = response.data {
    let result = data.task.move_wiki_to_docs_result;
    match result.status {
        0 => { /* Use result.obj_token, result.obj_type and result.url when present. */ }
        1 => { /* Check again later with the saved task ID. */ }
        -1 => { /* Inspect result.status_msg for the failure reason. */ }
        _ => { /* Leave the outcome unknown. */ }
    }
}
# Ok(())
# }
```

The SDK submits once without redirects or retries. If the response is
lost, check the source and destination before submitting again. Task reads
use the configured read retries and never poll automatically. The generic
`task.get` remains available for other task types. HTTP diagnostics redact
all Wiki task reads, including raw requests. Keep task IDs and returned
document links out of application logs.

## Deleting Wiki nodes and spaces

**Deletion is irreversible.** Check the target space, the node and its children
before submitting. Use a user or tenant token. A node lookup needs
`wiki:node:retrieve`, node deletion needs `wiki:node:create`, and space deletion
needs `wiki:space:write_only`. Task reads need `wiki:space:read` and the identity
that submitted the change.

Use `DeleteChildren::Promote` to move direct children to the deleted node's
parent or `DeleteChildren::Cascade` to remove the entire subtree. Neither is
selected automatically. `DeleteNodeQuery::new` takes a known space ID and Wiki
node token. To check the space and type against a lookup first, use
`DeleteNodeQuery::from_node` as shown below.

```rust,no_run
use larksuite_oapi_sdk_rs::service::wiki::{DeleteChildren, DeleteNodeQuery, WikiTaskState};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn remove(client: &LarkClient, space_id: &str, token: &str, option: &RequestOption) -> Result<Option<String>, LarkError> {
let wiki = client.wiki_v2();
let response = wiki.space.node_by_token(token, option).await?;
let node = response.data.and_then(|data| data.node)
    .ok_or_else(|| response.api_resp.missing_field("data.node"))?;
let query = DeleteNodeQuery::from_node(space_id, &node, "wiki", DeleteChildren::Promote)?;
let receipt = wiki.node.delete_with_options(&query, option).await?;
let task_id = receipt.task_id().map(str::to_owned);
# Ok(task_id)
# }

# async fn check(client: &LarkClient, task_id: &str, option: &RequestOption) -> Result<Option<WikiTaskState>, LarkError> {
let snapshot = client.wiki_v2().task.get_delete_node(task_id, option).await?;
let state = snapshot.data.map(|data| data.task.simple_task_result.state());
# Ok(state)
# }
```

The `wiki` type targets the node itself, including a shortcut. A document type
such as `docx` requires a matching original node and uses its `obj_token`.
A shortcut cannot be used to delete its source document. The existing
`node.delete` still sends a bodyless request and returns `EmptyResp`.

For an entire space, call `wiki.space.delete(space_id, option)` separately.
Both new deletion methods return a receipt. If `receipt.task_id()` is absent,
the deletion completed synchronously. Otherwise save the ID and use
`task.get_delete_node` or `task.get_delete_space` later. Space results are in
`data.task.delete_space_result`. Both result types expose the original
`status`, optional `status_msg` and a `state()` helper. Check for
`WikiTaskState::Succeeded` before assuming the deletion finished.

## Moving Drive documents into Wiki

A document moved to Wiki inherits permissions from its new parent. Use
`wiki:node:move` and a user or tenant identity with access to the source and
destination. An absent or empty parent token selects the space root. Set
`apply` to true only if you want to request approval when an immediate move
is unavailable.

```rust,no_run
use larksuite_oapi_sdk_rs::service::wiki::{MoveDocsToWikiReqBody, WikiMoveOutcome};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn submit(client: &LarkClient, space_id: &str, doc_token: &str, option: &RequestOption) -> Result<(), LarkError> {
let body = MoveDocsToWikiReqBody {
    obj_type: Some("docx".into()),
    obj_token: Some(doc_token.into()),
    apply: Some(false),
    ..Default::default()
};
let receipt = client.wiki_v2().node.move_docs_to_wiki(space_id, &body, option).await?;
match receipt.data.as_ref().and_then(|data| data.outcome()) {
    Some(WikiMoveOutcome::Completed(token)) => { /* Use the destination Wiki token. */ }
    Some(WikiMoveOutcome::ApprovalRequested) => { /* Wait for approval. */ }
    Some(WikiMoveOutcome::Queued(id)) => { /* Save the task ID for a later read. */ }
    _ => { /* Leave the outcome unresolved. */ }
}
# Ok(())
# }
```

Read a queued move with `wiki.task.get_move_docs_to_wiki(task_id, option)`
using the submitting identity and `wiki:space:read`. Inspect every item in
`data.task.move_result` for the destination node, numeric status and message.
The task's `state()` reports success only for a nonempty list of zeros. Any
negative status means failure. An empty list or unfamiliar positive status
leaves the outcome unknown. Task reads use normal read retries and never
start a polling loop.

**Retry change.** All typed Wiki space and node deletions and
`move_docs_to_wiki` now submit once, including the legacy methods. They
do not follow redirects or repeat the write after a timeout or token
rejection. If a response is lost, check the actual source and destination
before deciding whether to submit again. Keep task IDs and tokens private.

## File history and version downloads

Use a user or tenant token with `drive:file:download` and access to the uploaded
file. `client.drive().file.history` reads one page of tagged snapshots
(`only_tag=true`). The page size defaults to 20 and accepts 1–200. The separate
`file_version.list` API uses `/versions` and a page token.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::drive::FileHistoryQuery;

# async fn example(client: &LarkClient, token: &str, option: &RequestOption) -> Result<(), LarkError> {
let files = client.drive().file;
let query = FileHistoryQuery::new(token).page_size(50);
if let Some(page) = files.history(&query, option).await?.data {
    if let Some(cursor) = page.next_cursor() {
        let next = files.history(&query.last_edit_time(cursor), option).await?;
    }
    if let Some(version) = page.items.iter().flatten()
        .filter(|entry| entry.is_deleted == Some(false))
        .find_map(|entry| entry.version.as_deref())
    {
        let snapshot = files.download_version(token, version, option).await?;
        println!("Downloaded {} bytes", snapshot.data.len());
    }
}
# Ok(())
# }
```

When `has_more` is true, `next_cursor()` uses the final entry's `edit_time`,
including for a deleted version. If the page is empty or lacks a usable final
timestamp, it returns `None`. The SDK never follows the cursor automatically.

Pass the exact `version` string from history to `download_version`. The `tag`
field is a display number. Both the version and cursor take 1–19 decimal
digits. The SDK buffers the response in memory and returns the bytes and
optional server filename. A non-success HTTP status fails the versioned
download. The SDK never falls back to the latest file or writes to disk.
Use `file.download(token, option)` to fetch the latest file explicitly.

## Restoring and deleting file versions

Both operations require a user or tenant token with `drive:file:upload` and
write access to the uploaded file. Pass the exact 1–19 digit `version` string
from `file.history`, including any leading zeros. The display `tag` can also
look like a valid number, so check which field you selected.

- `file.revert_version` replaces the current file contents with the selected snapshot.
- `file.delete_version` **permanently deletes** the selected snapshot. Confirm
  the file and version in your application before calling it. The separate
  `file_version.delete` method uses a document version ID and object type.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn restore(client: &LarkClient, token: &str, version: &str, option: &RequestOption) -> Result<(), LarkError> {
client.drive().file.revert_version(token, version, option).await?;
# Ok(())
# }
```

Each method sends one write without first reading history. The SDK does
not retry it or follow redirects. If a timeout leaves the outcome uncertain,
check the current file and its history before deciding whether to try again.

## Requesting access

Call `client.drive().permission_member.apply` with a user access token scoped
to `docs:permission.member:apply`. The owner receives a request for view or
edit access and can see the optional remark. The SDK omits empty remarks.

Pass the bare resource token and its type (`doc`, `docx`, `sheet`, `file`,
`wiki`, `bitable`, `mindnote`, `slides` or `apps`). The SDK does not parse URLs.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::drive::{ApplyPermissionMemberReqBody, RequestedPermission};

# async fn example(client: &LarkClient, token: &str, user_token: &str) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token.into()),
    ..Default::default()
};
let body = ApplyPermissionMemberReqBody::new(RequestedPermission::View)
    .remark("I need to review the draft before Thursday's meeting.");
let response = client.drive().permission_member
    .apply(token, "docx", &body, &option).await?;
match response.data.and_then(|data| data.applied) {
    Some(true) => println!("Request submitted. Check access separately."),
    Some(false) => println!("Request was not submitted."),
    None => println!("The service did not report submission status."),
}
# Ok(())
# }
```

Use `RequestedPermission::Edit` to request editing access. Submission alone
does not grant access. The SDK never applies automatically after a failed
read, retries the request or follows redirects. Each user can request access
to the same document up to five times per day. Code `1063006` means the daily
limit has been reached. Code `1063007` means the target does not accept the
request.

## Secure labels

Use `client.drive_v2().secure_labels()` with a user access token. Listing
requires `docs:secure_label:readonly`. Updating requires
`docs:secure_label:write_only` and permission to change the target's label.
You can update a known label ID without calling the list API first.

### List available labels

`list` returns one page of labels available to the current user. The default
page size is 10 and the valid range is 1–10. Omit the language to use the
service default or select `zh`, `en` or `ja`. Use the exact `page_token` from
the response to continue with the same language.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::drive::v2::ListSecureLabelsQuery;

# async fn example(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let labels = client.drive_v2().secure_labels();
let query = ListSecureLabelsQuery::new().lang("en");
if let Some(page) = labels.list(&query, option).await?.data {
    let choices: Vec<_> = page.items.unwrap_or_default().into_iter()
        .filter_map(|label| Some((label.id?, label.name?)))
        .collect();
    if page.has_more != Some(false)
        && let Some(cursor) = page.page_token.as_deref().filter(|s| !s.is_empty())
    {
        let next = query.page(PageQuery::new().page_token(cursor));
        let second_page = labels.list(&next, option).await?;
    }
}
# Ok(())
# }
```

### Update a label

Confirm the target and choose the label's decimal `id`. Keep the ID as a
string, including leading zeros. Display names are localized and cannot be
used as IDs. Pass a bare file token and one of `doc`, `docx`, `sheet`, `file`,
`wiki`, `bitable`, `mindnote` or `slides`. The SDK does not resolve URLs.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn set_label(client: &LarkClient, file_token: &str, label_id: &str, option: &RequestOption) -> Result<(), LarkError> {
client.drive_v2().secure_labels()
    .update(file_token, "docx", label_id, option)
    .await?;
# Ok(())
# }
```

An update sends a single PATCH without retries or redirects. If Drive returns
`LarkError::Api` with code `1063013`, the downgrade needs approval in the
document. Complete that process before considering another update. After a
timeout, verify the file's current label before retrying.

## Renaming a file

Call `client.drive().file.update_title(file_token, file_type, new_title, &option)`
with the file's actual type, such as `docx`, `sheet`, `bitable` or `file`.
The SDK sends the complete title as supplied. For an uploaded file, include
the extension you want to keep. A blank title fails locally. The SDK does
not fetch metadata or resolve Wiki links before renaming.

Use a user or tenant token with write access to the target. The relevant
scope depends on the type, for example `docx:document:write_only` for Docx
or `sheets:spreadsheet:write_only` for Sheets.

## Creating a comment

Use `client.drive().file_comment.create_v2(file_token, &body, &option)`
with `docs:document.comment:create` or `docs:document.comment:write_only`.
Both user and tenant tokens are supported. This method accepts a
[`CreateFileCommentV2ReqBody`](../src/service/drive/v1/file_edits.rs).
The original `file_comment.create` still takes a `FileComment`.

Each reply element is text, a user mention or an HTTP(S) link. The SDK
preserves element order and passes text through without markup conversion.
It counts Unicode scalar values and rejects links longer than 2,000 characters
or combined text longer than 10,000 characters before sending the request.

| Target | Anchor |
| --- | --- |
| Whole Docx document | Omit the anchor |
| Docx block | `CommentAnchor::new(block_id)` |
| Sheet cell A1 | `CommentAnchor::sheet_cell(sheet_id, 0, 0)` |
| Base record | `CommentAnchor::base_record(table_id, record_id, view_id)` with file type `bitable` |
| Slide element | Set `slide_block_type` on `CommentAnchor::new(block_id)` |

Other file types may require an explicit anchor even for a whole-file
comment. The SDK never invents a block ID. Keep `comment_id` and `reply_id`
when available. Use `creation_time()` to read either a string or an integer
timestamp without assuming a time unit.

Both writes send one request without automatic retries or redirects.
After a timeout, check the current title or comments before resubmitting.
A returned `idempotency_key` does not guarantee a retry will be safe.

## Generate Minutes from a Drive file

For audio or video already in Drive, pass the `file_token` returned by
`client.drive().file.upload_all` or `upload_finish` to
`client.minutes().minutes.upload(&file_token, &option)`. Supply a user
access token with `minutes:minutes.upload:write`. The request sends only the
file token as JSON. The original media can be up to 6 GB and six hours long.

Keep the original `data.minute_url`. When the link contains a recognizable
Minutes path, `data.minute_token()` extracts a token for a later
`client.minutes().minutes.get(&token, None, &option)` call. The helper
returns `None` for unrecognized links. The SDK never follows the link or
polls for a transcript.

The SDK submits the file once. If the outcome is unclear, check Minutes
before trying again to avoid duplicate transcription. Platform error
`2091008` means the user has insufficient transcription quota. See
[API errors](api-errors.md) for diagnostic and privacy details.

## Reading a Minutes recording

Pass a bare token from an upload, [search](#searching-minutes) or
[meeting recording](vc-meetings.md#find-a-minutes-recording). Each read
accepts a user or tenant token, uses normal read retries and runs only
when called. If you disable the token cache and supply credentials
manually, pass a user or tenant token in `RequestOption`. These JSON reads
reject custom Authorization headers and file download mode before sending.

`client.minutes().minutes.get(token, None, option)` requires
`minutes:minutes.basic:read`. The [platform fields](https://github.com/larksuite/oapi-sdk-go/blob/e3861dc9810f9c7d766a1ec7d749caf8264c8fd1/service/minutes/v1/model.go#L149-L165)
`data.minute`, `token` and `title` map to the existing Rust names
`data.minutes`, `minutes_token` and `topic`. These Rust names also work
when decoding older payloads and remain the serialized field names.
`create_time` and `duration` are millisecond strings. An optional
`note_id` lets you [look up the note](vc-meetings.md#read-the-selected-note)
with `vc:note:read`.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::vc::Note;

async fn recording_note(
    client: &LarkClient,
    token: &str,
    option: &RequestOption,
) -> Result<Option<Note>, LarkError> {
    let detail = client.minutes().minutes.get(token, None, option).await?;
    let id = detail.data.and_then(|d| d.minutes).and_then(|m| m.note_id);
    let Some(id) = id.filter(|id| !id.trim().is_empty()) else {
        return Ok(None);
    };
    let response = client.vc().note().get(&id, None, option).await?;
    Ok(response.data.and_then(|d| d.note))
}
```

The media endpoint requires `minutes:minutes.media:export`. It returns
a pre-signed `download_url`, which the SDK preserves without following it.
Keep the complete URL private. If you fetch it separately, do not forward
Lark authorization headers.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn media_link(
    client: &LarkClient,
    token: &str,
    option: &RequestOption,
) -> Result<Option<String>, LarkError> {
    let response = client.minutes().minute_media.get(token, option).await?;
    Ok(response.data.and_then(|d| d.download_url)
        .filter(|url| !url.trim().is_empty()))
}
```

Use `minute_statistics.get` for viewing counts and the latest view time
of each visitor. `typed_statistics()` parses the existing `statistics`
JSON locally. Absent or null statistics return `Ok(None)`. An invalid
shape returns `LarkError::InvalidMinuteStatistics`. The raw field remains
available in both cases. Counts and Unix millisecond timestamps stay as
strings. A missing visitor list differs from an empty list.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::minutes::MinuteStatistics;

async fn viewing_statistics(
    client: &LarkClient,
    token: &str,
    option: &RequestOption,
) -> Result<Option<MinuteStatistics>, LarkError> {
    let response = client.minutes().minute_statistics
        .get(token, Some("open_id"), option).await?;
    match response.data {
        Some(data) => data.typed_statistics(),
        None => Ok(None),
    }
}
```

## Download a Minutes transcript

Use `client.minutes().transcript.download_by_query` with a bare minute token
and a user or tenant token that can access the recording. Choose `"txt"`
or `"srt"` with `file_format`. Omitted options use the platform defaults.
Passing `false` explicitly turns off the corresponding option.

```rust,no_run
use larksuite_oapi_sdk_rs::service::minutes::GetTranscriptQuery;
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

# async fn save(client: &LarkClient, minute_token: &str, option: &RequestOption) -> Result<(), Box<dyn std::error::Error>> {
let query = GetTranscriptQuery::new(minute_token)
    .file_format("srt")
    .need_speaker(false)
    .need_timestamp(true);
let file = client.minutes().transcript.download_by_query(&query, option).await?;
file.api_resp.check_status()?;
std::fs::write("meeting.srt", &file.data)?;
# Ok(())
# }
```

The SDK buffers the original bytes in `DownloadResp.data`. Choose your own
output path. Treat the optional `file_name` from `Content-Disposition` as
untrusted metadata. Only HTTP 200 can return a file. A nonzero platform code
in an `application/json` response returns an [API error](api-errors.md).
Plain text stays intact even if it looks like JSON.

The existing `get` and `get_by_query` methods expect JSON transcript data.
Use `download_by_query` for file responses without setting `file_download`.

## Requesting access to Minutes

Use `client.minutes().minutes.apply_permission` to ask the owner for access
to one recording. Pass its bare minute token and use the same identity that
needs access. A user token requests access for that user. A tenant token,
including one managed by the SDK, requests access for the app. Approval
for one identity leaves the other identity's permissions unchanged. If both
tokens are supplied, the SDK uses the user token.

Both identities require `minutes:permission:apply`. Owner approval cannot
add a missing OAuth scope. This example requests view access for a user.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::minutes::RequestedPermission;

# async fn example(client: &LarkClient, minute_token: &str, user_token: &str) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token.into()),
    ..Default::default()
};
client.minutes().minutes
    .apply_permission(minute_token, RequestedPermission::View, &option)
    .await?;
# Ok(())
# }
```

Choose `RequestedPermission::Edit` to request editing access. A successful
`EmptyResp` confirms submission only. The owner still decides whether to
grant access. A failed read never triggers an automatic application. Each explicit
call sends one request without retries, redirects or identity changes.

## Searching Minutes

Use `client.minutes().minutes.search(&query, option)` to read one page with
a user or tenant token and `minutes:minutes.search:read`. Provide a keyword
of up to 50 Unicode characters, a filter, or both. Filter by creator or
participant open IDs and by creation time. Either time bound can stand
alone. Use RFC 3339 with an offset or `Z`. Set the page size to 1–30 or
omit it to use the service default.

The SDK requests `create_time_desc` by default, following the
[official CLI](https://github.com/larksuite/cli/commit/39aaf9fca0e08825b51f6d8c6c617bf781db761b).
Keep the same identity, sort order and filters when resuming. Check each
page's `notice` for truncated queries or incomplete results.

This example searches by participant and time alone. The caller selects a
recording before making a separate [artifact read](#reading-minutes-artifacts),
which also requires `minutes:minutes.artifacts:read`.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::minutes::{MinuteSearchItem, SearchMinutesQuery};

# async fn read_selected(client: &LarkClient, option: &RequestOption, select: impl Fn(&MinuteSearchItem) -> bool) -> Result<Option<String>, LarkError> {
let minutes = client.minutes().minutes;
let query = SearchMinutesQuery::new()
    .participant_ids(&["ou_member"])
    .start_time("2026-12-01T00:00:00+08:00")
    .page_size(15);
let mut pages = minutes.search_pages(query, option);
while let Some(page) = pages.next().await? {
    let Some(data) = page.data else { continue };
    if data.notice.is_some() {
        eprintln!("Check the search notice for incomplete results");
    }
    for item in data.items.into_iter().flatten() {
        if select(&item) {
            if let Some(token) = item.token {
                let result = minutes.artifacts(&token, option).await?;
                return Ok(result.data.and_then(|artifacts| artifacts.summary));
            }
        }
    }
}
Ok(None)
# }
```

Each `next().await` fetches one page, including an empty page with a
continuation. Save `pages.next_page_token()` and pass it to `query.page_token`
to resume. A failed fetch leaves the cursor available for retry. A missing
or repeated `page_token` with `has_more: true` ends traversal with an error.
Search uses normal read retries and never requests permission or loads
artifacts automatically. Keep successful results and cursors out of logs.

## Reading Minutes artifacts

Call `client.minutes().minutes.artifacts` with a bare minute token and a user
or tenant token with `minutes:minutes.artifacts:read`. One GET returns the
available summary, chapters, to-dos, keywords and transcript text. Chapter
offsets are decimal strings in milliseconds. For a formatted TXT or SRT file,
use [transcript download](#download-a-minutes-transcript).

The configured read retry policy applies. Platform code `2091003` means
generation is still in progress. Decide when to read again. The SDK does
not poll or request permission. A missing list is distinct from an empty
list, and an absent completion state is unknown.

This example returns the IDs of open items for a caller to select before
[editing a to-do](#editing-to-dos). Keep the returned recording content
and identifiers out of logs.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

async fn open_todo_ids(
    client: &LarkClient,
    minute_token: &str,
    option: &RequestOption,
) -> Result<Option<Vec<String>>, LarkError> {
    let response = client.minutes().minutes.artifacts(minute_token, option).await?;
    let todos = response.data.and_then(|data| data.minute_todos);
    Ok(todos.map(|items| {
        items.into_iter()
            .filter(|item| item.is_done == Some(false))
            .filter_map(|item| item.todo_id)
            .collect()
    }))
}
```

## Create a Minutes clip

Use a user token and the bare token of a completed recording. The
[Minutes clip API](https://github.com/larksuite/oapi-sdk-go/blob/c0b5b498/service/minutes/v1/resource.go#L67-L90)
requires permission to create clips and enough storage for the owner.
A clip cannot itself be the source of another clip.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::minutes::ClipRange;

# async fn clip(client: &LarkClient, source: &str, option: &RequestOption) -> Result<(), LarkError> {
let ranges = [ClipRange::new(0, 12_000)?, ClipRange::new(30_000, 42_000)?];
let result = client.minutes().minutes.clip(source, &ranges, Some("Highlights"), option).await?;
if let Some(clip) = result.data {
    let token = clip.minute_token();
    // Keep the original link even if the token cannot be extracted.
    let link = clip.minute_url;
#   let _ = (token, link);
}
# Ok(())
# }
```

Each range must exceed 1,000 milliseconds. Minutes combines the ranges
into one clip and merges adjacent or overlapping intervals. Omit the title
with `None` for a generated title. A successful request confirms submission.
The media and transcript may still be processing. Typed and raw calls send
once. Check for the clip before resubmitting after a timeout.

## Editing Minutes

Use a user token with `minutes:minutes:update` and edit access to the
recording. An app's approved access does not grant that user permission.
Pass the bare minute token and nonblank text. The SDK preserves the original
text, including Markdown indentation and trailing newlines.

**`replace_summary` overwrites the entire AI summary.** The example below
also needs [artifact read access](#reading-minutes-artifacts). It appends a
decision only when the server returns a summary. Reading and replacing are
separate operations. A concurrent edit can still be overwritten.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn edit(client: &LarkClient, minute_token: &str, user_token: &str) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token.into()),
    ..Default::default()
};
let minutes = client.minutes().minutes;
minutes.update_topic(minute_token, "Release review", &option).await?;

let response = minutes.artifacts(minute_token, &option).await?;
if let Some(mut summary) = response.data.and_then(|data| data.summary) {
    summary.push_str("\n\n## Decisions\n\n- Publish the release notes on Friday.\n");
    minutes.replace_summary(minute_token, &summary, &option).await?;
}
# Ok(())
# }
```

These are independent writes. A failed summary replacement leaves a successful
title change in place. Each call makes one attempt without redirects or
retries. After a timeout, check the current content before writing again.
Platform code `2091005` indicates missing edit access and `2091008` indicates
insufficient transcription or AI quota. See [API errors](api-errors.md)
for the diagnostic information retained on failure.

### Editing to-dos

Use `edit_todos` with a user token that has `minutes:minutes:update` and edit
access to the recording. Pass a single operation or mix operations in a
nonempty slice. The SDK checks the entire slice before sending one request
in the supplied order. It neither reads the list nor requests access.

Use the [artifact read](#reading-minutes-artifacts) to find the
`todo_id` of each item to change. Adding or updating a to-do requires nonblank
plain text and an explicit completion status. To reopen an item, include
its text and set `is_done` to `false`.

```rust,no_run
use larksuite_oapi_sdk_rs::service::minutes::TodoOperation;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn edit(client: &LarkClient, minute_token: &str, user_token: &str) -> Result<(), LarkError> {
let option = RequestOption {
    user_access_token: Some(user_token.into()),
    ..Default::default()
};
let edits = [
    TodoOperation::Add { content: "Send the release notes", is_done: false },
    TodoOperation::Update { todo_id: "99", content: "Review the draft", is_done: true },
    TodoOperation::Delete { todo_id: "88" },
];
client.minutes().minutes.edit_todos(minute_token, &edits, &option).await?;
# Ok(())
# }
```

`EmptyResp` acknowledges the request as a whole. It gives no per-item
counts or guarantee of atomicity. The SDK skips retries and redirects.
After a timeout, check the current list before adding an item again.

### Editing a Minutes transcript

Use a user token with `minutes:minutes:readonly` to look up speakers.
The [official CLI guide](https://github.com/larksuite/cli/blob/ed1250820a5838b150a94488a8ecde50a0bdf009/skills/lark-meeting/references/lark-minutes-speaker-replace.md)
describes the speaker list as an internal endpoint. Its availability may vary.
Both writes require `minutes:minutes:update` and edit access. Each makes one
attempt without a preliminary lookup, redirect or retry.

**Reassigning a speaker changes all their utterances.** Choose the opaque
`speaker_id` after checking the transcript if display names repeat. The
destination must be the new speaker's open ID (`ou_` prefix). The SDK never
chooses a speaker by name.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn reassign(client: &LarkClient, minute_token: &str, selected_id: &str, option: &RequestOption) -> Result<(), LarkError> {
let transcript = client.minutes().transcript;
let list = transcript.list_speakers(minute_token, option).await?;
if let Some(speakers) = list.data.and_then(|data| data.speakers)
    && speakers.iter().any(|speaker| speaker.speaker_id == selected_id)
{
    transcript.replace_speaker(minute_token, selected_id, "ou_new", option).await?;
}
# Ok(())
# }
```

**Check each source word after a batch edit.** Supply at least one pair.
The SDK trims source words, rejects blank or duplicate sources and preserves
target text exactly, including an empty string. Match results by source word.

```rust,no_run
use larksuite_oapi_sdk_rs::service::minutes::WordReplacement;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

# async fn correct(client: &LarkClient, minute_token: &str, option: &RequestOption) -> Result<(), LarkError> {
let edits = [
    WordReplacement::new("Open API", "OpenAPI"),
    WordReplacement::new("web hook", "webhook"),
];
let result = client.minutes().transcript.replace_words(minute_token, &edits, option).await?;
let counts = result.data.and_then(|data| data.replace_word_counts);
let open_api_count = counts.as_ref()
    .and_then(|items| items.iter().find(|item| item.source_word == "Open API"))
    .and_then(|item| item.replace_count);
# let _ = open_api_count;
# Ok(())
# }
```

A positive count confirms replacements. Zero means no matches. A missing
list, entry or count leaves that outcome unknown. Check the transcript after
a timeout or an unknown outcome and avoid repeating successful edits.
Platform codes include `2091001` for an unknown speaker, `2091110` for a
concurrent editor and `2091111` for unmatched words.

## Reading personal storage usage

Call `client.drive_v2().quota_details().get(user_id, &option)` with the
current user's `user_id` and a user token with `drive:quota_detail:read_one`.
The service only returns the caller's usage. Check `biz_infos` for each
service's usage and `unlimited` flag, and `user_quota`, `department_quota`
and `is_tenant_quota_exceeded` for the applicable limits. Byte counts are
decimal strings. Parse them as integers for arithmetic and preserve missing
limits separately from zero.
