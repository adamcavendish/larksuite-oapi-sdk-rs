use serde::{Deserialize, Serialize};

use super::MessageResource;
use super::batch::valid_id;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{ChatId, MessageId, ReceivedId, ThreadId};
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest, validate_user_or_tenant_json};
use crate::service::im::v1::{UserIdType, UserIds, user_id_type};
use crate::service::search_cursor::{SearchCursor, continuation};

/// Keyword, filters and pagination for IM v1 message search.
#[derive(Clone, Copy, Serialize)]
#[must_use]
pub struct SearchMessageQuery<'a> {
    query: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<MessageSearchFilter<'a>>,
    #[serde(skip)]
    page: PageQuery<'a>,
    #[serde(skip)]
    user_id_type: Option<UserIdType>,
}

#[derive(Clone, Copy, Default, Serialize)]
struct MessageSearchFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    from_ids: Option<UserIds<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_ids: Option<&'a [ChatId]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    include_attachment_types: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from_types: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exclude_from_types: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    at_chatter_ids: Option<UserIds<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_type: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_at_me: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    time_range: Option<TimeRange<'a>>,
}

#[derive(Clone, Copy, Default, Serialize)]
struct TimeRange<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    start_time: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_time: Option<&'a str>,
}

impl<'a> SearchMessageQuery<'a> {
    /// Search for up to 50 Unicode characters. Use an empty keyword for filters alone.
    pub fn new(query: &'a str) -> Self {
        Self {
            query,
            filter: None,
            page: PageQuery::new(),
            user_id_type: None,
        }
    }

    /// Set a positive page size and/or an opaque starting cursor. Defaults to server pagination.
    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    /// Select the user ID format for the search.
    pub fn user_id_type(mut self, value: UserIdType) -> Self {
        self.user_id_type = Some(value);
        self
    }

    /// Restrict results to the specified senders.
    pub fn from_ids(mut self, ids: UserIds<'a>) -> Self {
        self.filter.get_or_insert_default().from_ids = Some(ids);
        self
    }

    /// Restrict results to the specified chats (`oc_` IDs).
    pub fn chat_ids(mut self, ids: &'a [ChatId]) -> Self {
        self.filter.get_or_insert_default().chat_ids = Some(ids);
        self
    }

    /// Match attachments such as files, images, videos or links.
    pub fn include_attachment_types(mut self, types: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().include_attachment_types = Some(types);
        self
    }

    /// Include sender types such as `user` or `bot`.
    pub fn from_types(mut self, types: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().from_types = Some(types);
        self
    }

    /// Exclude sender types. The include and exclude lists must be disjoint.
    pub fn exclude_from_types(mut self, types: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().exclude_from_types = Some(types);
        self
    }

    /// Match mentions of these users, including mentions of everyone.
    pub fn at_chatter_ids(mut self, ids: UserIds<'a>) -> Self {
        self.filter.get_or_insert_default().at_chatter_ids = Some(ids);
        self
    }

    /// Select a chat type such as `group` or `p2p`.
    pub fn chat_type(mut self, value: &'a str) -> Self {
        self.filter.get_or_insert_default().chat_type = Some(value);
        self
    }

    /// Filter by mentions of the caller. Explicit false is sent unchanged.
    pub fn is_at_me(mut self, enabled: bool) -> Self {
        self.filter.get_or_insert_default().is_at_me = Some(enabled);
        self
    }

    /// Set the ISO 8601 start time with offset, earlier than the end if supplied.
    pub fn start_time(mut self, value: &'a str) -> Self {
        self.filter
            .get_or_insert_default()
            .time_range
            .get_or_insert_default()
            .start_time = Some(value);
        self
    }

    /// Set the ISO 8601 end time with offset.
    pub fn end_time(mut self, value: &'a str) -> Self {
        self.filter
            .get_or_insert_default()
            .time_range
            .get_or_insert_default()
            .end_time = Some(value);
        self
    }

    fn validate(&self) -> Result<Option<&'static str>, LarkError> {
        if self.query.chars().count() > 50 {
            return Err(LarkError::out_of_range(
                "keyword",
                "search keyword exceeds 50 characters",
            ));
        }
        if self.page.page_token.is_some_and(str::is_empty) {
            return Err(LarkError::missing(
                "page_token",
                "expected nonempty page_token",
            ));
        }
        if self.page.page_size.is_some_and(|size| size <= 0) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be positive",
            ));
        }
        let filter = self.filter.unwrap_or_default();
        let range = filter.time_range.unwrap_or_default();
        let user_id_type = user_id_type(
            self.user_id_type,
            [filter.from_ids, filter.at_chatter_ids]
                .into_iter()
                .flatten(),
        )?;
        if filter.chat_ids.is_some_and(<[ChatId]>::is_empty) {
            return Err(LarkError::missing_parameter("chat_ids"));
        }
        if [filter.chat_type, range.start_time, range.end_time]
            .into_iter()
            .flatten()
            .any(|s| s.trim().is_empty())
        {
            return Err(LarkError::missing("search", "blank search parameter"));
        }
        for values in [
            filter.from_types,
            filter.exclude_from_types,
            filter.include_attachment_types,
        ]
        .into_iter()
        .flatten()
        {
            if values.is_empty() || values.iter().any(|s| s.trim().is_empty()) {
                return Err(LarkError::missing(
                    "filter",
                    "expected nonempty search filter values",
                ));
            }
        }
        if filter
            .chat_ids
            .unwrap_or_default()
            .iter()
            .any(|id| !valid_id(id.as_str(), "oc_"))
        {
            return Err(LarkError::invalid(
                "chat_id",
                "expected a chat ID starting with oc_",
            ));
        }
        if let (Some(include), Some(exclude)) = (filter.from_types, filter.exclude_from_types)
            && include.iter().any(|ty| exclude.contains(ty))
        {
            return Err(LarkError::conflict(
                "sender_type",
                "conflicting sender types",
            ));
        }
        Ok(user_id_type)
    }
}

/// A match in the search index. Read full content separately with [MessageResource::mget].
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MessageSearchItem {
    /// Search result ID.
    pub id: Option<String>,
    /// Display information provided by the service.
    pub display_info: Option<String>,
    /// Identifiers and positions of the matching message.
    pub meta_data: Option<MessageSearchMeta>,
}

redacted_debug!(MessageSearchItem);

/// Message metadata returned by IM search.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MessageSearchMeta {
    /// Message ID for subsequent lookups.
    #[serde(default)]
    pub message_id: ReceivedId<MessageId>,
    /// Message type as returned in the `type` field.
    #[serde(rename = "type")]
    pub message_type: Option<String>,
    /// Creation time as supplied by the service.
    pub create_time: Option<String>,
    /// Last update time as supplied by the service.
    pub update_time: Option<String>,
    /// Position in the chat.
    pub position: Option<i64>,
    /// Chat containing the message.
    #[serde(default)]
    pub chat_id: ReceivedId<ChatId>,
    /// Sender ID. The server omits the namespace and may supply an
    /// unrecognized form, so retain the original value.
    pub from_id: Option<crate::JsonValue>,
    /// Thread containing the message.
    #[serde(default)]
    pub thread_id: ReceivedId<ThreadId>,
    /// Position within the thread.
    pub thread_position: Option<i64>,
    /// Whether this is a one-to-one chat.
    pub is_p2p_chat: Option<bool>,
}

redacted_debug!(MessageSearchMeta);

/// One page, including notices about truncated queries or incomplete results.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SearchMessageRespData {
    /// Matches on this page. An empty page may have a continuation.
    pub items: Option<Vec<MessageSearchItem>>,
    /// Total matches reported by the server.
    pub total: Option<i64>,
    /// Whether the service reports more pages.
    pub has_more: Option<bool>,
    /// Primary continuation field.
    pub page_token: Option<String>,
    /// Alternate continuation field.
    pub next_page_token: Option<String>,
    /// Additional search information from the service.
    pub notice: Option<String>,
}

redacted_debug!(SearchMessageRespData);

impl SearchMessageRespData {
    /// Prefer a nonempty `page_token` over `next_page_token` while more pages exist.
    pub fn next_page_token(&self) -> Option<&str> {
        continuation(
            self.has_more,
            self.page_token.as_deref(),
            self.next_page_token.as_deref(),
        )
    }
}

impl_resp!(SearchMessageResp, SearchMessageRespData, redacted);

impl<'a> MessageResource<'a> {
    /// Search one page with a user or tenant token and `search:message`.
    /// This POST read uses normal retries and makes no additional lookups.
    pub async fn search(
        &self,
        query: &SearchMessageQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchMessageResp, LarkError> {
        let user_id_type = query.validate()?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v1/messages/search",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .page_query(query.page)
        .query("user_id_type", user_id_type)
        .json_body(query)?
        .send_response::<SearchMessageRespData, SearchMessageResp>()
        .await
    }

    /// Start a lazy traversal at the supplied cursor, preserving each page's notice.
    pub fn search_pages<'b>(
        &self,
        query: SearchMessageQuery<'b>,
        option: &'b RequestOption,
    ) -> MessageSearchPages<'b>
    where
        'a: 'b,
    {
        MessageSearchPages {
            resource: self.clone(),
            query,
            option,
            cursor: SearchCursor::new(query.page.page_token),
        }
    }
}

/// A resumable search. No requests are made until [Self::next] is called.
#[must_use]
pub struct MessageSearchPages<'a> {
    resource: MessageResource<'a>,
    query: SearchMessageQuery<'a>,
    option: &'a RequestOption,
    cursor: SearchCursor,
}

impl MessageSearchPages<'_> {
    /// Cursor for the next request, including after a failed fetch.
    pub fn next_page_token(&self) -> Option<&str> {
        self.cursor.token()
    }

    /// Fetch one page, even if empty. Missing or repeated continuation tokens
    /// terminate the traversal with an error. A failed fetch can be retried.
    pub async fn next(&mut self) -> Result<Option<SearchMessageResp>, LarkError> {
        if self.cursor.done() {
            return Ok(None);
        }
        let mut query = self.query;
        query.page.page_token = self.cursor.token();
        let response = self.resource.search(&query, self.option).await?;
        let data = response.data.as_ref();
        self.cursor.advance(
            data.is_some_and(|page| page.has_more == Some(true)),
            data.and_then(SearchMessageRespData::next_page_token),
        )?;
        Ok(Some(response))
    }
}
