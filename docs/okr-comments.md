# OKR v2 comments

Use `client.okr_v2().comments()` to read and manage comments on cycles,
progress updates, objectives and key results. Pass target and comment IDs as
positive signed 64-bit decimal strings.

| Operations | Token | Scope |
| --- | --- | --- |
| `list`, `get` | User or tenant | `okr:okr.comment.readonly` |
| `create`, `patch`, `solve`, `reopen` | User | `okr:okr.comment.writeonly` |
| `delete` | User | `okr:okr.comment.delete` |

## Read a page or a single comment

`list` fetches one page in server order. The default and maximum size is 100.
Pass the cursor from `next_page_token()` to resume. The SDK leaves thread
grouping to the caller. `get` fetches one comment by ID.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::okr::v2::{CommentTarget, CommentUserIdType};

# async fn read(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
let comments = client.okr_v2().comments().user_id_type(CommentUserIdType::UnionId);
let target = CommentTarget::Objective("123");
let page = PageQuery::new().page_size(20);
if let Some(first) = comments.list(target, page, option).await?.data {
    if let Some(cursor) = first.next_page_token() {
        let second = comments.list(target, page.page_token(cursor), option).await?;
    }
}
# Ok(())
# }
```

The handle defaults to `open_id`. It also accepts `union_id`, `user_id` and
`user_key` through `CommentUserIdType`. Deletion takes no user ID query.

## Create, reply and edit

Choose one anchor for each new comment.

| Target | New discussion | Existing discussion |
| --- | --- | --- |
| Cycle or progress | `Entity` | `ReplyTo(comment_id)` |
| Objective or key result | `SelectedText(text)` or `SelectAll` | `ReplyTo(comment_id)` |

`ReplyTo` takes a **comment ID**. For objectives and key results it joins
the referenced selection thread, so the service may omit `ref_comment_id`.
Use `selection.id` to group comments sharing a selection.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::okr::v2::{CommentAnchor, CommentContent, CommentTarget};

# async fn post(client: &LarkClient, user: &RequestOption) -> Result<(), LarkError> {
let comments = client.okr_v2().comments();
let created = comments.create(
    CommentTarget::KeyResult("456"),
    CommentAnchor::SelectedText("response time"),
    CommentContent::Text("Can we include the 95th percentile?"),
    user,
).await?;
if let Some(id) = created.data.and_then(|data| data.comment_id) {
    comments.patch(&id, CommentContent::Text("Can we include P95 and P99?"), user).await?;
}
# Ok(())
# }
```

`Text` builds one paragraph. For formatted text or mentions, pass a
`CommentContent::RichText` borrowing a `JsonValue` with a nonempty `blocks`
array. Read responses retain the server's content object. `SelectAll` uses
the official CLI's wildcard encoding, one asterisk per Unicode scalar in
the comment's text runs and formatted mentions. It needs text or a mention.
`patch` updates only the content.

## Resolve, reopen or delete

`solve` and `reopen` can change an entire selection thread. Inspect
`affected_comments` for the returned changes. `delete` permanently removes
only the given comment. Reopening cannot undo deletion.

Each write is attempted once, without an implicit lookup, redirect or
automatic retry. After a timeout, check the discussion before resubmitting.
See [API errors](api-errors.md#sensitive-requests) for diagnostic redaction.
