use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::MinutesResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest, validate_user_or_tenant_json};
use crate::service::search_cursor::SearchCursor;

/// Search visible Minutes recordings by keyword, people or creation time.
#[derive(Clone, Copy, Serialize)]
#[must_use]
pub struct SearchMinutesQuery<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<MinutesFilter<'a>>,
    sorter: &'a str,
    #[serde(skip)]
    page: PageQuery<'a>,
    #[serde(skip)]
    user_id_type: Option<&'a str>,
}

#[derive(Clone, Copy, Default, Serialize)]
struct MinutesFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    owner_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    participant_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    create_time: Option<CreationTime<'a>>,
}

#[derive(Clone, Copy, Default, Serialize)]
struct CreationTime<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    start_time: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_time: Option<&'a str>,
}

impl Default for SearchMinutesQuery<'_> {
    fn default() -> Self {
        Self {
            query: None,
            filter: None,
            sorter: "create_time_desc",
            page: PageQuery::new(),
            user_id_type: None,
        }
    }
}

impl<'a> SearchMinutesQuery<'a> {
    /// Supply at least one keyword or filter before sending. The SDK requests
    /// newest first (`create_time_desc`) by default, matching the official CLI.
    pub fn new() -> Self {
        Self::default()
    }

    /// Match a keyword of up to 50 Unicode characters. Omit for filters alone.
    pub fn query(mut self, value: &'a str) -> Self {
        self.query = Some(value);
        self
    }

    /// Filter by the creators' open IDs.
    pub fn owner_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().owner_ids = Some(ids);
        self
    }

    /// Match recordings joined by any of these participants (open IDs).
    pub fn participant_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().participant_ids = Some(ids);
        self
    }

    /// Lower creation time bound in RFC 3339 with an explicit offset or Z.
    pub fn start_time(mut self, value: &'a str) -> Self {
        self.filter
            .get_or_insert_default()
            .create_time
            .get_or_insert_default()
            .start_time = Some(value);
        self
    }

    /// Upper creation time bound in RFC 3339 with an explicit offset or Z.
    pub fn end_time(mut self, value: &'a str) -> Self {
        self.filter
            .get_or_insert_default()
            .create_time
            .get_or_insert_default()
            .end_time = Some(value);
        self
    }

    /// Override the default order with a platform sorter.
    pub fn sorter(mut self, value: &'a str) -> Self {
        self.sorter = value;
        self
    }

    /// Set the user ID type in the URL. People filters still take open IDs.
    pub fn user_id_type(mut self, value: &'a str) -> Self {
        self.user_id_type = Some(value);
        self
    }

    /// Request 1–30 results. Omit to leave the page size to the service.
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
        if self.query.is_none() && self.filter.is_none() {
            return Err(LarkError::IllegalParam(
                "expected a Minutes keyword or filter".into(),
            ));
        }
        if self
            .query
            .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 50)
        {
            return Err(LarkError::IllegalParam(
                "expected a nonblank query of up to 50 characters".into(),
            ));
        }
        if self.sorter.trim().is_empty() || self.user_id_type.is_some_and(|s| s.trim().is_empty()) {
            return Err(LarkError::IllegalParam(
                "blank sorter or user_id_type".into(),
            ));
        }
        if self.page.page_size.is_some_and(|n| !(1..=30).contains(&n)) {
            return Err(LarkError::IllegalParam("page_size must be 1–30".into()));
        }
        if self.page.page_token.is_some_and(str::is_empty) {
            return Err(LarkError::IllegalParam("empty page_token".into()));
        }
        let filter = self.filter.unwrap_or_default();
        for ids in [filter.owner_ids, filter.participant_ids]
            .into_iter()
            .flatten()
        {
            if ids.is_empty()
                || ids.iter().any(|id| {
                    !id.starts_with("ou_") || id.len() == 3 || id.contains(char::is_whitespace)
                })
            {
                return Err(LarkError::IllegalParam(
                    "expected a nonempty list of open IDs".into(),
                ));
            }
        }
        if let Some(range) = filter.create_time {
            let parse = |value: &str| {
                OffsetDateTime::parse(value, &Rfc3339).map_err(|_| {
                    LarkError::IllegalParam("expected an RFC 3339 creation time with offset".into())
                })
            };
            let start = range.start_time.map(parse).transpose()?;
            let end = range.end_time.map(parse).transpose()?;
            if let (Some(start), Some(end)) = (start, end)
                && start > end
            {
                return Err(LarkError::IllegalParam(
                    "start_time must not follow end_time".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Metadata included with a Minutes search result.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MinuteSearchMeta {
    /// Link to open the recording.
    pub app_link: Option<String>,
    /// Cover image URL.
    pub avatar: Option<String>,
    /// Recording description.
    pub description: Option<String>,
}

/// A matching recording, without a follow-up detail request.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MinuteSearchItem {
    /// Bare token for [MinutesResource::artifacts] or [MinutesResource::get].
    pub token: Option<String>,
    /// Display snippet, which can include highlight tags.
    pub display_info: Option<String>,
    /// Recording metadata, when included.
    pub meta_data: Option<MinuteSearchMeta>,
}

/// A single search page, including any warning about incomplete results.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SearchMinutesRespData {
    /// Matches in server order. An empty page can have a continuation.
    pub items: Option<Vec<MinuteSearchItem>>,
    /// Total matches reported on this page.
    pub total: Option<i64>,
    /// Whether more results are available.
    pub has_more: Option<bool>,
    /// Opaque continuation returned by the server.
    pub page_token: Option<String>,
    /// Information about query truncation or incomplete results.
    pub notice: Option<String>,
}

impl SearchMinutesRespData {
    /// The nonempty continuation when the server reports more results.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|s| self.has_more == Some(true) && !s.is_empty())
    }
}

impl_resp!(SearchMinutesResp, SearchMinutesRespData);

impl<'a> MinutesResource<'a> {
    /// Search one page with a user or tenant token and `minutes:minutes.search:read`.
    /// This POST read uses ordinary retries and does not fetch artifacts or request access.
    pub async fn search(
        &self,
        query: &SearchMinutesQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchMinutesResp, LarkError> {
        query.validate()?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/minutes/v1/minutes/search",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .page_query(query.page)
        .query("user_id_type", query.user_id_type)
        .json_body(query)?
        .send_response::<SearchMinutesRespData, SearchMinutesResp>()
        .await
    }

    /// Start a lazy traversal at the supplied cursor, preserving notices per page.
    pub fn search_pages<'b>(
        &self,
        query: SearchMinutesQuery<'b>,
        option: &'b RequestOption,
    ) -> MinutesSearchPages<'b>
    where
        'a: 'b,
    {
        MinutesSearchPages {
            resource: MinutesResource {
                config: self.config,
            },
            query,
            option,
            cursor: SearchCursor::new(query.page.page_token),
        }
    }
}

/// Resumable search for Minutes recordings.
#[must_use]
pub struct MinutesSearchPages<'a> {
    resource: MinutesResource<'a>,
    query: SearchMinutesQuery<'a>,
    option: &'a RequestOption,
    cursor: SearchCursor,
}

impl MinutesSearchPages<'_> {
    /// Cursor for the next request, including after a failed fetch.
    pub fn next_page_token(&self) -> Option<&str> {
        self.cursor.token()
    }

    /// Fetch one page, even if empty. A missing or repeated continuation stops
    /// the traversal with an error. A failed fetch leaves the cursor available.
    pub async fn next(&mut self) -> Result<Option<SearchMinutesResp>, LarkError> {
        if self.cursor.done() {
            return Ok(None);
        }
        let mut query = self.query;
        query.page.page_token = self.cursor.token();
        let response = self.resource.search(&query, self.option).await?;
        let data = response.data.as_ref();
        self.cursor.advance(
            data.is_some_and(|page| page.has_more == Some(true)),
            data.and_then(SearchMinutesRespData::next_page_token),
        )?;
        Ok(Some(response))
    }
}
