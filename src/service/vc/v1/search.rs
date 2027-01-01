use serde::{Deserialize, Serialize};

use super::MeetingResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest, validate_user_or_tenant_json};
use crate::service::search_cursor::SearchCursor;
use crate::service::search_filter::{
    TimeRange, validate_keyword, validate_open_ids, validate_page,
};

/// Search visible meetings by keyword, participants, organizers, room or start time.
#[derive(Clone, Copy, Default, Serialize)]
#[must_use]
pub struct SearchMeetingsQuery<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    meeting_filter: Option<MeetingFilter<'a>>,
    #[serde(skip)]
    page: PageQuery<'a>,
}

#[derive(Clone, Copy, Default, Serialize)]
struct MeetingFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    organizer_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    participant_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    open_room_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_time: Option<TimeRange<'a>>,
}

impl<'a> SearchMeetingsQuery<'a> {
    /// Supply at least one keyword or filter before sending.
    pub fn new() -> Self {
        Self::default()
    }

    /// Match a keyword of up to 50 Unicode characters. Omit for filters alone.
    pub fn query(mut self, value: &'a str) -> Self {
        self.query = Some(value);
        self
    }

    /// Filter by the organizers' open IDs.
    pub fn organizer_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.meeting_filter.get_or_insert_default().organizer_ids = Some(ids);
        self
    }

    /// Match any of up to 128 participant open IDs.
    pub fn participant_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.meeting_filter.get_or_insert_default().participant_ids = Some(ids);
        self
    }

    /// Lower meeting start time bound in RFC 3339 with an explicit offset or Z.
    pub fn start_time(mut self, value: &'a str) -> Self {
        self.meeting_filter
            .get_or_insert_default()
            .start_time
            .get_or_insert_default()
            .start_time = Some(value);
        self
    }

    /// Upper meeting start time bound in RFC 3339 with an explicit offset or Z.
    pub fn end_time(mut self, value: &'a str) -> Self {
        self.meeting_filter
            .get_or_insert_default()
            .start_time
            .get_or_insert_default()
            .end_time = Some(value);
        self
    }

    /// Match any of up to 128 meeting room open IDs.
    pub fn open_room_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.meeting_filter.get_or_insert_default().open_room_ids = Some(ids);
        self
    }

    /// Request 1–30 results. The platform defaults to 15 and documents a
    /// maximum of 150 results across all pages.
    pub fn page_size(mut self, value: i32) -> Self {
        self.page.page_size = Some(value);
        self
    }

    /// Resume from an opaque cursor with the same search and identity.
    pub fn page_token(mut self, value: &'a str) -> Self {
        self.page.page_token = Some(value);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.query.is_none() && self.meeting_filter.is_none() {
            return Err(LarkError::missing(
                "keyword",
                "expected a meeting keyword or filter",
            ));
        }
        validate_keyword(self.query)?;
        validate_page(self.page)?;
        let filter = self.meeting_filter.unwrap_or_default();
        for ids in [filter.organizer_ids, filter.participant_ids]
            .into_iter()
            .flatten()
        {
            validate_open_ids(ids)?;
        }
        if filter.participant_ids.is_some_and(|ids| ids.len() > 128) {
            return Err(LarkError::out_of_range(
                "participants",
                "expected at most 128 participants",
            ));
        }
        if let Some(ids) = filter.open_room_ids
            && (ids.is_empty()
                || ids.len() > 128
                || ids
                    .iter()
                    .any(|id| id.is_empty() || id.contains(char::is_whitespace)))
        {
            return Err(LarkError::out_of_range(
                "room_ids",
                "expected 1–128 room IDs",
            ));
        }
        if let Some(range) = filter.start_time {
            range.validate("meeting start time")?;
        }
        Ok(())
    }
}

/// Metadata included with a meeting search result.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MeetingSearchMeta {
    /// Link to open the meeting.
    pub app_link: Option<String>,
    /// Cover image URL.
    pub avatar: Option<String>,
    /// Meeting description.
    pub description: Option<String>,
}

/// A matching meeting, without a follow-up detail request.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MeetingSearchItem {
    /// Meeting ID for [MeetingResource::get].
    pub id: Option<String>,
    /// Display snippet, which can include highlight tags.
    pub display_info: Option<String>,
    /// Meeting metadata, when included.
    pub meta_data: Option<MeetingSearchMeta>,
}

/// A single search page, including any warning about incomplete results.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SearchMeetingsRespData {
    /// Matches in server order. An empty page can have a continuation.
    pub items: Option<Vec<MeetingSearchItem>>,
    /// Total matches reported on this page.
    pub total: Option<i64>,
    /// Whether more results are available.
    pub has_more: Option<bool>,
    /// Opaque continuation returned by the server.
    pub page_token: Option<String>,
    /// Information about query truncation or incomplete results.
    pub notice: Option<String>,
}

impl SearchMeetingsRespData {
    /// The nonempty continuation when the server reports more results.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|s| self.has_more == Some(true) && !s.is_empty())
    }
}

impl_resp!(SearchMeetingsResp, SearchMeetingsRespData);

impl<'a> MeetingResource<'a> {
    /// Search one page with a user or tenant token and `vc:meeting.search:read`.
    /// This preview endpoint uses ordinary retries and does not fetch individual meetings.
    pub async fn search(
        &self,
        query: &SearchMeetingsQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchMeetingsResp, LarkError> {
        query.validate()?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/vc/v1/meetings/search",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .page_query(query.page)
        .json_body(query)?
        .send_response::<SearchMeetingsRespData, SearchMeetingsResp>()
        .await
    }

    /// Start a lazy traversal at the supplied cursor, preserving notices per page.
    pub fn search_pages<'b>(
        &self,
        query: SearchMeetingsQuery<'b>,
        option: &'b RequestOption,
    ) -> MeetingSearchPages<'b>
    where
        'a: 'b,
    {
        MeetingSearchPages {
            resource: MeetingResource {
                config: self.config,
            },
            query,
            option,
            cursor: SearchCursor::new(query.page.page_token),
        }
    }
}

/// Resumable search for meetings, retaining each page’s notice.
#[must_use]
pub struct MeetingSearchPages<'a> {
    resource: MeetingResource<'a>,
    query: SearchMeetingsQuery<'a>,
    option: &'a RequestOption,
    cursor: SearchCursor,
}

impl MeetingSearchPages<'_> {
    /// Cursor for the next request, including after a failed fetch.
    pub fn next_page_token(&self) -> Option<&str> {
        self.cursor.token()
    }

    /// Fetch one page, even if empty. A missing or repeated continuation stops
    /// the traversal with an error. A failed fetch leaves the cursor available.
    pub async fn next(&mut self) -> Result<Option<SearchMeetingsResp>, LarkError> {
        if self.cursor.done() {
            return Ok(None);
        }
        let mut query = self.query;
        query.page.page_token = self.cursor.token();
        let response = self.resource.search(&query, self.option).await?;
        let data = response.data.as_ref();
        self.cursor.advance(
            data.is_some_and(|page| page.has_more == Some(true)),
            data.and_then(SearchMeetingsRespData::next_page_token),
        )?;
        Ok(Some(response))
    }
}
