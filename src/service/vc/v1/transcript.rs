use serde::Deserialize;

use super::NoteResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_json};
use crate::service::search_cursor::SearchCursor;

/// Text representation requested for a unified note transcript.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NoteTranscriptFormat {
    /// Markdown, including the original line breaks.
    Markdown,
    /// Unformatted transcript text.
    PlainText,
}

impl NoteTranscriptFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::PlainText => "plain_text",
        }
    }
}

/// Read a unified note transcript in the selected language and format.
#[derive(Clone, Copy)]
#[must_use]
pub struct NoteTranscriptQuery<'a> {
    note_id: &'a str,
    format: NoteTranscriptFormat,
    locale: &'a str,
    cursor_id: Option<&'a str>,
}

impl<'a> NoteTranscriptQuery<'a> {
    /// Use a note ID and locale such as `zh_cn` or `en_us`. Each request
    /// asks for 200 entries, matching the official CLI.
    pub fn new(note_id: &'a str, format: NoteTranscriptFormat, locale: &'a str) -> Self {
        Self {
            note_id,
            format,
            locale,
            cursor_id: None,
        }
    }

    /// Resume from a previous page's cursor with the same note, format and locale.
    pub fn cursor_id(mut self, value: &'a str) -> Self {
        self.cursor_id = Some(value.trim());
        self
    }
}

// Preserve opaque strings and large integer cursors without passing through f64.
fn cursor_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Cursor {
        Text(String),
        Number(u64),
    }
    Ok(
        Option::<Cursor>::deserialize(d)?.map(|cursor| match cursor {
            Cursor::Text(value) => value.trim().to_owned(),
            Cursor::Number(value) => value.to_string(),
        }),
    )
}

/// Text returned for a single page. Concatenate chunks without adding separators.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct NoteTranscript {
    /// Markdown chunk when requested.
    pub markdown: Option<String>,
    /// Plain text chunk when requested.
    pub plain_text: Option<String>,
}

/// One page of the unified transcript.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct NoteTranscriptData {
    /// Returned content, which can be absent on an empty page.
    pub transcript: Option<NoteTranscript>,
    /// Whether to request another page.
    pub has_more: bool,
    /// Continuation as a string even when the service sends a JSON integer.
    #[serde(default, deserialize_with = "cursor_string")]
    pub next_cursor_id: Option<String>,
}

impl std::fmt::Debug for NoteTranscriptData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoteTranscriptData")
            .field("has_more", &self.has_more)
            .finish_non_exhaustive()
    }
}

impl_resp!(NoteTranscriptResp, NoteTranscriptData);

impl<'a> NoteResource<'a> {
    /// Read one page with a user token and `vc:note:read`. Use this only for
    /// unified notes. This request does not look up the note type first.
    pub async fn transcript(
        &self,
        query: &NoteTranscriptQuery<'_>,
        option: &RequestOption,
    ) -> Result<NoteTranscriptResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("note_id", query.note_id)?;
        if query.locale.trim().is_empty() {
            return Err(LarkError::IllegalParam("blank transcript locale".into()));
        }
        if matches!(query.cursor_id, Some("" | "0")) {
            return Err(LarkError::IllegalParam("invalid transcript cursor".into()));
        }
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/vc/v1/notes/:note_id/unified_note_transcript",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("note_id", query.note_id)
        .query("format", query.format.as_str())
        .query("locale", query.locale)
        .query("page_size", 200)
        .query("cursor_id", query.cursor_id)
        .send_response::<NoteTranscriptData, NoteTranscriptResp>()
        .await?;
        if response.data.is_none() {
            return Err(response
                .api_resp
                .invalid_sensitive_response("VC note transcript", "missing page data"));
        }
        Ok(response)
    }

    /// Traverse one unified transcript lazily using the same user and options.
    pub fn transcript_pages<'b>(
        &self,
        query: NoteTranscriptQuery<'b>,
        option: &'b RequestOption,
    ) -> NoteTranscriptPages<'b>
    where
        'a: 'b,
    {
        NoteTranscriptPages {
            resource: NoteResource {
                config: self.config,
            },
            query,
            option,
            cursor: SearchCursor::new(query.cursor_id),
        }
    }
}

/// Page-by-page access to a unified note transcript.
#[must_use]
pub struct NoteTranscriptPages<'a> {
    resource: NoteResource<'a>,
    query: NoteTranscriptQuery<'a>,
    option: &'a RequestOption,
    cursor: SearchCursor,
}

impl NoteTranscriptPages<'_> {
    /// Cursor for the next request, retained after a failed fetch.
    pub fn next_cursor_id(&self) -> Option<&str> {
        self.cursor.token()
    }

    /// Fetch one page. Missing, zero or cyclic continuations stop traversal
    /// with an error. A failed fetch can be retried from the same cursor.
    pub async fn next(&mut self) -> Result<Option<NoteTranscriptResp>, LarkError> {
        if self.cursor.done() {
            return Ok(None);
        }
        let mut query = self.query;
        query.cursor_id = self.cursor.token();
        let response = self.resource.transcript(&query, self.option).await?;
        let data = response.data.as_ref();
        self.cursor.advance(
            data.is_some_and(|page| page.has_more),
            data.and_then(|page| page.next_cursor_id.as_deref())
                .filter(|id| !matches!(*id, "" | "0")),
        )?;
        Ok(Some(response))
    }
}
