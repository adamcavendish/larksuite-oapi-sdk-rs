# Drive files and storage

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

## Reading personal storage usage

Call `client.drive_v2().quota_details().get(user_id, &option)` with the
current user's `user_id` and a user token with `drive:quota_detail:read_one`.
The service only returns the caller's usage. Check `biz_infos` for each
service's usage and `unlimited` flag, and `user_quota`, `department_quota`
and `is_tenant_quota_exceeded` for the applicable limits. Byte counts are
decimal strings. Parse them as integers for arithmetic and preserve missing
limits separately from zero.
