use serde::{Deserialize, Serialize};

use super::CalendarEventResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    PageQuery, RestRequest, validate_path_id, validate_user_or_tenant_json,
};

/// A single page of filtered event search results. Use `"primary"` for the
/// caller's primary calendar. The query is sent even when it is empty.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct CalendarEventSearchQuery<'a> {
    pub calendar_id: &'a str,
    pub query: &'a str,
    pub user_id_type: Option<&'a str>,
    pub page: PageQuery<'a>,
    filter: SearchFilter<'a>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
struct SearchFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    calendar_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attendee_user_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attendee_chat_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    meeting_room_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    time_range: Option<SearchTimeRange<'a>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct SearchTimeRange<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    start_time: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_time: Option<&'a str>,
}

#[derive(Serialize)]
struct SearchBody<'a> {
    query: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<SearchFilter<'a>>,
}

impl<'a> CalendarEventSearchQuery<'a> {
    pub fn new(calendar_id: &'a str, query: &'a str) -> Self {
        Self {
            calendar_id,
            query,
            user_id_type: None,
            page: PageQuery::new(),
            filter: SearchFilter::default(),
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    /// Page sizes range from 1 to 30. The service default is 20.
    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    pub fn calendar_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.calendar_ids = Some(ids);
        self
    }

    pub fn attendee_user_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.attendee_user_ids = Some(ids);
        self
    }

    pub fn attendee_chat_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.attendee_chat_ids = Some(ids);
        self
    }

    pub fn meeting_room_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.meeting_room_ids = Some(ids);
        self
    }

    /// Pass RFC 3339 timestamps. The SDK leaves missing bounds to the service.
    pub fn time_range(mut self, start_time: Option<&'a str>, end_time: Option<&'a str>) -> Self {
        self.filter.time_range =
            (start_time.is_some() || end_time.is_some()).then_some(SearchTimeRange {
                start_time,
                end_time,
            });
        self
    }
}

/// Search cards can include an RFC 3339 time or a calendar timestamp.
/// All-day events use `date`.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CalendarEventSearchTime {
    pub date: Option<String>,
    pub date_time: Option<String>,
    /// Unix seconds encoded as a string.
    pub timestamp: Option<String>,
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CalendarEventSearchMetadata {
    pub app_link: Option<String>,
    pub calendar_id: Option<String>,
    pub event_id: Option<String>,
    pub start: Option<CalendarEventSearchTime>,
    pub end: Option<CalendarEventSearchTime>,
    pub is_all_day: Option<bool>,
    /// Whether the matching event is a webinar.
    pub is_webinar: Option<bool>,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CalendarEventSearchItem {
    /// Text returned by the service, including any `<h>…</h>` highlights.
    pub display_info: Option<String>,
    pub meta_data: Option<CalendarEventSearchMetadata>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CalendarEventSearchRespData {
    pub items: Option<Vec<CalendarEventSearchItem>>,
    pub has_more: Option<bool>,
    pub page_token: Option<String>,
}

impl CalendarEventSearchRespData {
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct EventShareInfo {
    /// Treat the link as private. It can contain a share token.
    pub share_link: Option<String>,
}

impl_resp!(CalendarEventSearchResp, CalendarEventSearchRespData);
impl_resp!(EventShareInfoResp, EventShareInfo);

impl CalendarEventResource<'_> {
    /// Search for event cards with user or tenant credentials and a scope
    /// such as `calendar:calendar.event:read`. Unlike [`Self::search`], this
    /// returns highlighted matches with metadata. No details are fetched.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::calendar::CalendarEventSearchQuery;
    /// use larksuite_oapi_sdk_rs::service::common::PageQuery;
    /// # async fn example(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
    /// let events = client.calendar().event;
    /// let search = CalendarEventSearchQuery::new("primary", "Planning")
    ///     .attendee_user_ids(&["ou_user"])
    ///     .time_range(Some("2026-04-01T00:00:00+08:00"), None)
    ///     .page(PageQuery::new().page_size(10));
    /// let first = events.search_event(&search, option).await?;
    /// if let Some(cursor) = first.data.as_ref().and_then(|data| data.next_page_token()) {
    ///     let next = search.page(search.page.page_token(cursor));
    ///     let second = events.search_event(&next, option).await?;
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn search_event(
        &self,
        query: &CalendarEventSearchQuery<'_>,
        option: &RequestOption,
    ) -> Result<CalendarEventSearchResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("calendar_id", query.calendar_id)?;
        if query
            .page
            .page_size
            .is_some_and(|size| !(1..=30).contains(&size))
        {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 30",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/search_event",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .query("user_id_type", query.user_id_type)
        .page_query(query.page)
        .json_body(&SearchBody {
            query: query.query,
            filter: (query.filter != SearchFilter::default()).then_some(query.filter),
        })?
        .send_response::<CalendarEventSearchRespData, CalendarEventSearchResp>()
        .await
    }

    /// Read an event's share link without following it. Accepts a user or
    /// tenant token with a scope such as `calendar:calendar.event:read`.
    pub async fn share_info(
        &self,
        calendar_id: &str,
        event_id: &str,
        option: &RequestOption,
    ) -> Result<EventShareInfoResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("calendar_id", calendar_id)?;
        validate_path_id("event_id", event_id)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/share_info",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("calendar_id", calendar_id)
        .path_param("event_id", event_id)
        .send_response::<EventShareInfo, EventShareInfoResp>()
        .await
    }
}
