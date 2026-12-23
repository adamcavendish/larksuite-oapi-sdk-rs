# Meeting search, notes and transcripts

Use `client.vc().meeting` to find meetings and `client.vc().note()` to
read notes. A [generated note event](events-and-channels.md#subscribe-to-minutes-and-video-conference-events)
already supplies the note ID in `payload.event`, so its handler can skip
search and meeting lookup. Each read below issues its own request.

| Operation | Identity | Result |
| --- | --- | --- |
| `meeting.search` / `search_pages` | User or tenant, `vc:meeting.search:read` | Meeting IDs, snippets, metadata and per-page notices |
| `meeting.get` | User or tenant | Meeting details and an optional note ID |
| `meeting.related_artifacts` | User or tenant | Document tokens visible to the caller |
| `meeting_recording.get` | User or tenant, `vc:record:readonly` | Recording link and optional Minutes token via `minute_token()` |
| `note().get` | User or tenant, `vc:note:read` | Note layout, generated documents, references and source |
| `note().transcript` / `transcript_pages` | User, `vc:note:read` | Markdown or plain text chunks for a unified note |

## Search and select a meeting

The [Go SDK](https://github.com/larksuite/oapi-sdk-go/blob/e3861dc9810f9c7d766a1ec7d749caf8264c8fd1/service/vc/v1/resource.go#L635-L664)
marks meeting search as a preview. Supply at least one condition. Keywords
accept up to 50 characters. Organizer and participant filters use open IDs.
Time bounds apply to the meeting start and require RFC 3339 with a time zone.
You can supply either bound alone.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::vc::SearchMeetingsQuery;

async fn search(
    client: &LarkClient,
    option: &RequestOption,
    mut show_page: impl FnMut(Option<String>, Vec<String>),
) -> Result<(), LarkError> {
    let query = SearchMeetingsQuery::new()
        .participant_ids(&["ou_participant"])
        .start_time("2026-12-01T00:00:00+08:00")
        .page_size(15);
    let mut pages = client.vc().meeting.search_pages(query, option);
    while let Some(response) = pages.next().await? {
        if let Some(page) = response.data {
            let ids = page.items.unwrap_or_default().into_iter()
                .filter_map(|item| item.id)
                .collect();
            show_page(page.notice, ids);
        }
    }
    Ok(())
}
```

The service defaults to 15 results per page, accepts 1–30 and documents a
[150-result limit](https://github.com/larksuite/oapi-sdk-go/blob/e3861dc9810f9c7d766a1ec7d749caf8264c8fd1/service/vc/v1/model.go#L18059-L18073).
A notice may indicate incomplete results. Narrow the search if necessary.
Use `search(&query, option)` for one page and `query.page_token(token)` to
resume later with the same filters and identity.

## Read the selected note

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::vc::Note;

async fn meeting_note(
    client: &LarkClient,
    meeting_id: &str,
    option: &RequestOption,
) -> Result<Option<Note>, LarkError> {
    let vc = client.vc();
    let detail = vc.meeting.get(meeting_id, None, option).await?;
    let Some(id) = detail.data.and_then(|d| d.meeting).and_then(|m| m.note_id) else {
        return Ok(None);
    };
    let response = vc.note().get(&id, None, option).await?;
    Ok(response.data.and_then(|d| d.note))
}
```

For document tokens alone, use
`client.vc().meeting.related_artifacts(meeting_id, option)`. This selects
`query_mode=1` and returns `data.related_artifacts` independently of
`data.meeting`. Keep absent fields distinct from empty strings. A token
can be omitted for lack of field permission or returned as an empty string
when the caller has permission but no document is available.

On a note, `note_doc_token()` identifies the main document and
`verbatim_doc_token()` identifies a separate transcript document.
`display_type()` preserves unknown codes. Only type 2 indicates a unified
note. Document tokens, note IDs and [Minutes recording tokens](drive-files.md#searching-minutes)
are different identifiers.

## Find a Minutes recording

Use `meeting_recording.get` to look up a recording by meeting ID. The
[official CLI](https://github.com/larksuite/cli/blob/7f640c3ba298099fe0234e110da1b8eab00b5d79/shortcuts/vc/vc_recording.go#L42-L84)
extracts the Minutes token from the recording link. The SDK's
`minute_token()` reads the path locally and leaves `recording.url` intact.
An absent or unrecognized link returns `None`. Recording IDs and note IDs
cannot substitute for Minutes tokens.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::minutes::MinutesInfo;

async fn recording_details(
    client: &LarkClient,
    meeting_id: &str,
    option: &RequestOption,
) -> Result<Option<MinutesInfo>, LarkError> {
    let response = client.vc().meeting_recording.get(meeting_id, None, option).await?;
    let Some(token) = response.data.and_then(|d| d.recording)
        .and_then(|r| r.minute_token()) else {
        return Ok(None);
    };
    let detail = client.minutes().minutes.get(&token, None, option).await?;
    Ok(detail.data.and_then(|d| d.minutes))
}
```

The second request needs `minutes:minutes.basic:read`. If a recording
already came from [Minutes search](drive-files.md#searching-minutes),
use the selected token directly to [read its details](drive-files.md#reading-a-minutes-recording).

## Read a unified transcript

Call this [CLI-backed endpoint](https://github.com/larksuite/cli/blob/7f640c3ba298099fe0234e110da1b8eab00b5d79/shortcuts/note/note_transcript.go#L165-L211)
when `note.is_unified()` is true. Supply a user token, an explicit locale
and either `Markdown` or `PlainText`. The SDK does not fetch note metadata
or write a local file. The example returns content only after all requests
succeed. For long transcripts, process each page as it arrives.

```rust,no_run
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use larksuite_oapi_sdk_rs::service::vc::{NoteTranscriptFormat, NoteTranscriptQuery};

async fn markdown(
    client: &LarkClient,
    note_id: &str,
    user_token: &str,
) -> Result<String, LarkError> {
    let option = RequestOption {
        user_access_token: Some(user_token.into()),
        ..Default::default()
    };
    let query = NoteTranscriptQuery::new(note_id, NoteTranscriptFormat::Markdown, "zh_cn");
    let mut pages = client.vc().note().transcript_pages(query, &option);
    let mut text = String::new();
    while let Some(page) = pages.next().await? {
        if let Some(chunk) = page.data.and_then(|d| d.transcript).and_then(|t| t.markdown) {
            text.push_str(&chunk);
        }
    }
    Ok(text)
}
```

Each transcript page requests 200 entries. To read one page, call
`transcript(&query, &option)`. Use `query.cursor_id(cursor)` to resume.
Both page readers follow continuations even on empty pages. A failed
request leaves the cursor available for retry. A missing or repeated
continuation when more pages are expected ends traversal with an error.
Treat successful responses as private, including raw bytes and cursors.
