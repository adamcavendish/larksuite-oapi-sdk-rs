# Search tasks and task lists

Use `client.task_v2()` with a user token or a tenant token for task and
task list searches. When token management is enabled, omitting the token
searches as the tenant. Pass an explicit user token for personal searches.
Related tasks always require an explicit user token.
These reads use the configured retry policy. A rejected user token never
falls back to tenant credentials.

| Method | Scope | Result |
| --- | --- | --- |
| `task.search` | `task:task:read` | Task search hits and the page notice |
| `tasklist.search` | `task:tasklist:read` | Task list search hits and the page notice |
| `task.list_related` | `task:task:read` | Tasks related to the user in ascending update order |

## Search by keyword or filters

Set a keyword, filters or both. Search results include the ID, display
snippet and any metadata the service provides. Highlight tags in
`display_info` are untrusted text. The SDK makes no detail requests.
Check each page's `notice` for a truncated query or incomplete results.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::task::v2::{SearchTaskV2Query, SearchTasklistV2Query};

# async fn search(client: &LarkClient, option: &RequestOption, resume: Option<&str>) -> Result<(), LarkError> {
let tasks = client.task_v2();
let query = SearchTaskV2Query::new()
    .assignee_ids(&["ou_member"])
    .completed(false)
    .due_end("2027-01-01T00:00:00Z")
    .page(PageQuery::new().page_size(20).page_token(resume));
let mut pages = tasks.task.search_pages(query, option);
while let Some(response) = pages.next().await? {
    if let Some(page) = response.data {
        let hits = page.items.unwrap_or_default();
        println!("Received {} matches", hits.len());
        if page.notice.is_some() {
            println!("The service returned a search notice for this page");
        }
    }
}

let lists = SearchTasklistV2Query::new()
    .query("release")
    .creator_ids(&["ou_creator"])
    .created_after("2026-01-01T00:00:00+08:00");
let first = tasks.tasklist.search(&lists, option).await?;
let total = first.data.and_then(|page| page.total);
# let _ = total;
# Ok(())
# }
```

Task searches accept creator, assignee, follower, completion and due time
filters. Omitting `completed` includes both states. Task list searches
accept up to 50 Unicode characters and filter by creator and creation time.
The SDK sends creator IDs in `filter.creator_ids` for tasks and
`filter.user_id` for lists. Use `user_id_type` to specify the ID format.
Time bounds are RFC 3339 strings with an offset or Z. Supply either bound
or both. The start must precede the end by instant.

Search page sizes range from 1 to 30 and default to 15 on the server.
`PageQuery` and `user_id_type` go in the URL. Only `query` and the optional
`filter` go in the JSON body. A filter-only search sends an empty keyword.

## Read related tasks

The related task endpoint includes tasks the user is responsible for,
follows, created or assigned. It returns full `TaskV2` records. Use
`task_updated_time` for an update filter in Unix milliseconds. The page
token is a separate opaque value.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::task::v2::ListRelatedTaskV2Query;

# async fn read(client: &LarkClient, option: &RequestOption) -> Result<Option<String>, LarkError> {
let query = ListRelatedTaskV2Query::new()
    .completed(false)
    .task_updated_time("1775555156000");
let mut pages = client.task_v2().task.list_related_pages(query, option);
let first = pages.next().await?.and_then(|response| response.data);
let tasks = first.map(|page| page.items).unwrap_or_default();
let resume = pages.next_page_token().map(str::to_owned);
# let _ = tasks;
# Ok(resume)
# }
```

Both `search_pages` methods and `list_related_pages` fetch one page per
`next()`. An empty page can have a continuation. Save `next_page_token()`
and pass it through `PageQuery` with the same filters and identity to resume.
A failed fetch keeps the cursor for retry. If `has_more` is true but the
cursor is missing, empty or repeated, traversal stops with
`LarkError::MissingPageToken` or `LarkError::RepeatedPageToken`.
