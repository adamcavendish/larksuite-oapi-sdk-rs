use serde::{Deserialize, Serialize};

use super::V2;
use crate::JsonValue;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{ChatId, ReceivedId};
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest, validate_user_or_tenant_json};
use crate::service::im::v1::{ActorId, UserIdType, UserIds, user_id_type};
use crate::service::search_cursor::{SearchCursor, continuation};

/// Visibility categories accepted by IM v2 chat search.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChatSearchType {
    /// Private chats.
    Private,
    /// External chats.
    External,
    /// Public chats the caller has joined.
    PublicJoined,
    /// Public chats the caller has not joined.
    PublicNotJoined,
}

/// Chat modes use different names in filters and returned metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum ChatSearchMode {
    /// Ordinary group chat (`default` in the request).
    #[serde(rename = "default")]
    Group,
    /// Topic chat (`thread` in the request).
    #[serde(rename = "thread")]
    Topic,
}

/// Descending sort order for chat results.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ChatSearchSorter {
    /// Most recently created first.
    CreateTimeDesc,
    /// Most recently updated first.
    UpdateTimeDesc,
    /// Largest membership first.
    MemberCountDesc,
}

#[derive(Clone, Copy, Default, Serialize)]
struct ChatSearchFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    search_types: Option<&'a [ChatSearchType]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    chat_modes: Option<&'a [ChatSearchMode]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    member_ids: Option<UserIds<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_manager: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    disable_search_by_user: Option<bool>,
}

/// A search for visible chats by keyword, members or both.
#[derive(Clone, Copy, Default, Serialize)]
#[must_use]
pub struct SearchChatV2Query<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<ChatSearchFilter<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sorter: Option<ChatSearchSorter>,
    #[serde(skip)]
    page: PageQuery<'a>,
    #[serde(skip)]
    user_id_type: Option<UserIdType>,
}

impl<'a> SearchChatV2Query<'a> {
    /// Supply at least a keyword or member IDs before sending.
    pub fn new() -> Self {
        Self::default()
    }

    /// Search for up to 50 Unicode characters, passed verbatim.
    pub fn query(mut self, value: &'a str) -> Self {
        self.query = Some(value);
        self
    }

    /// Restrict results to these visibility categories.
    pub fn search_types(mut self, values: &'a [ChatSearchType]) -> Self {
        self.filter.get_or_insert_default().search_types = Some(values);
        self
    }

    /// Select one or both distinct modes.
    pub fn chat_modes(mut self, values: &'a [ChatSearchMode]) -> Self {
        self.filter.get_or_insert_default().chat_modes = Some(values);
        self
    }

    /// Filter by 1–50 members. Use open IDs unless selecting another ID type.
    pub fn member_ids(mut self, values: UserIds<'a>) -> Self {
        self.filter.get_or_insert_default().member_ids = Some(values);
        self
    }

    /// Restrict to chats the caller created or manages when true.
    pub fn is_manager(mut self, value: bool) -> Self {
        self.filter.get_or_insert_default().is_manager = Some(value);
        self
    }

    /// Disable matching by member name when true.
    pub fn disable_search_by_user(mut self, value: bool) -> Self {
        self.filter.get_or_insert_default().disable_search_by_user = Some(value);
        self
    }

    /// Set the order. Omit to use the service default.
    pub fn sorter(mut self, value: ChatSearchSorter) -> Self {
        self.sorter = Some(value);
        self
    }

    /// Set the user ID type in the URL.
    pub fn user_id_type(mut self, value: UserIdType) -> Self {
        self.user_id_type = Some(value);
        self
    }

    /// Request 1–100 results per page. Omit to use the service default.
    pub fn page_size(mut self, value: i32) -> Self {
        self.page.page_size = Some(value);
        self
    }

    /// Resume from an opaque cursor with the same identity and filters.
    pub fn page_token(mut self, value: &'a str) -> Self {
        self.page.page_token = Some(value);
        self
    }

    fn validate(&self) -> Result<Option<&'static str>, LarkError> {
        let filter = self.filter.unwrap_or_default();
        if self.query.is_none() && filter.member_ids.is_none() {
            return Err(LarkError::missing("query", "expected query or member_ids"));
        }
        if self
            .query
            .is_some_and(|s| s.trim().is_empty() || s.chars().count() > 50)
        {
            return Err(LarkError::invalid(
                "query",
                "expected a nonblank query of up to 50 characters",
            ));
        }
        let user_id_type = user_id_type(self.user_id_type, filter.member_ids)?;
        if let Some(ids) = filter.member_ids {
            let open_ids = ids.kind() == UserIdType::OpenId;
            if !(1..=50).contains(&ids.len())
                || ids.any(|id| {
                    id.is_empty()
                        || id.contains(char::is_whitespace)
                        || (open_ids && (!id.starts_with("ou_") || id.len() == 3))
                })
            {
                return Err(LarkError::out_of_range(
                    "member_ids",
                    "expected 1–50 valid member IDs",
                ));
            }
        }
        if filter.search_types.is_some_and(|types| types.is_empty()) {
            return Err(LarkError::missing("search_types", "empty search_types"));
        }
        if let Some(modes) = filter.chat_modes
            && !matches!(modes, [_])
            && !matches!(modes, [a, b] if a != b)
        {
            return Err(LarkError::conflict(
                "chat_modes",
                "expected one or two distinct chat modes",
            ));
        }
        if self.page.page_size.is_some_and(|n| !(1..=100).contains(&n)) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be 1–100",
            ));
        }
        if self.page.page_token.is_some_and(str::is_empty) {
            return Err(LarkError::missing("page_token", "empty page_token"));
        }
        Ok(user_id_type)
    }
}

/// One IM v2 chat search result.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct ChatSearchItem {
    /// Search result ID.
    pub id: Option<String>,
    /// Display snippet with highlighted matches.
    pub display_info: Option<String>,
    /// Chat information, when provided.
    pub meta_data: Option<ChatSearchMeta>,
}

redacted_debug!(ChatSearchItem);

/// Metadata for a visible group chat.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct ChatSearchMeta {
    /// Open chat ID for subsequent chat operations.
    #[serde(default)]
    pub chat_id: ReceivedId<ChatId>,
    /// ISO 8601 creation time.
    pub create_time: Option<String>,
    /// ISO 8601 update time.
    pub update_time: Option<String>,
    /// Whether the chat is external.
    pub external: Option<bool>,
    /// Server mode, such as `group` or `topic`.
    pub chat_mode: Option<String>,
    /// Chat description.
    pub description: Option<String>,
    /// Avatar URL.
    pub avatar: Option<String>,
    /// Chat name.
    pub name: Option<String>,
    /// Owner identifier.
    pub owner_id: Option<JsonValue>,
    /// Kind of owner identifier.
    pub owner_id_type: Option<JsonValue>,
    /// Tenant key.
    pub tenant_key: Option<String>,
    /// Chat status as reported by the service.
    pub chat_status: Option<String>,
}

redacted_debug!(ChatSearchMeta);

impl ChatSearchMeta {
    /// Interpret `owner_id` using the kind supplied by the platform.
    pub fn owner(&self) -> Result<Option<ActorId>, LarkError> {
        ActorId::from_wire(self.owner_id_type.as_ref(), self.owner_id.as_ref())
    }
}

/// One page of chat matches, including any search notice.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SearchChatV2RespData {
    /// Matches in server order. An empty page can have a continuation.
    pub items: Option<Vec<ChatSearchItem>>,
    /// Total matches reported on this page.
    pub total: Option<i64>,
    /// Whether more results are available.
    pub has_more: Option<bool>,
    /// Primary continuation.
    pub page_token: Option<String>,
    /// Alternate continuation.
    pub next_page_token: Option<String>,
    /// Information about truncation or incomplete results.
    pub notice: Option<String>,
}

redacted_debug!(SearchChatV2RespData);

impl SearchChatV2RespData {
    /// Prefer a nonempty `page_token` while more pages exist.
    pub fn next_page_token(&self) -> Option<&str> {
        continuation(
            self.has_more,
            self.page_token.as_deref(),
            self.next_page_token.as_deref(),
        )
    }
}

impl_resp_v2!(SearchChatV2Resp, SearchChatV2RespData, redacted);

/// Visible group chats accessible through IM v2.
#[derive(Clone, Copy)]
pub struct ChatV2Resource<'a> {
    config: &'a Config,
}

impl<'a> V2<'a> {
    /// Access IM v2 chat operations.
    pub fn chat(&self) -> ChatV2Resource<'a> {
        ChatV2Resource {
            config: self.chat_button.config,
        }
    }
}

impl<'a> ChatV2Resource<'a> {
    /// Read one page with a user or tenant token and `im:chat:read`.
    /// This POST read uses normal retries without additional chat lookups.
    pub async fn search(
        &self,
        query: &SearchChatV2Query<'_>,
        option: &RequestOption,
    ) -> Result<SearchChatV2Resp, LarkError> {
        let user_id_type = query.validate()?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v2/chats/search",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .page_query(query.page)
        .query("user_id_type", user_id_type)
        .json_body(query)?
        .send_v2_response::<SearchChatV2RespData, SearchChatV2Resp>()
        .await
    }

    /// Traverse pages lazily, starting at the supplied cursor.
    pub fn search_pages<'b>(
        &self,
        query: SearchChatV2Query<'b>,
        option: &'b RequestOption,
    ) -> ChatSearchPages<'b>
    where
        'a: 'b,
    {
        ChatSearchPages {
            resource: *self,
            query,
            option,
            cursor: SearchCursor::new(query.page.page_token),
        }
    }
}

/// Resumable IM v2 chat search, preserving each page and its notice.
#[must_use]
pub struct ChatSearchPages<'a> {
    resource: ChatV2Resource<'a>,
    query: SearchChatV2Query<'a>,
    option: &'a RequestOption,
    cursor: SearchCursor,
}

impl ChatSearchPages<'_> {
    /// Cursor for the next fetch, including after a failed request.
    pub fn next_page_token(&self) -> Option<&str> {
        self.cursor.token()
    }

    /// Fetch one page. Missing or repeated continuations terminate traversal
    /// with an error. A failed request leaves the current cursor available.
    pub async fn next(&mut self) -> Result<Option<SearchChatV2Resp>, LarkError> {
        if self.cursor.done() {
            return Ok(None);
        }
        let mut query = self.query;
        query.page.page_token = self.cursor.token();
        let response = self.resource.search(&query, self.option).await?;
        let data = response.data.as_ref();
        self.cursor.advance(
            data.is_some_and(|page| page.has_more == Some(true)),
            data.and_then(SearchChatV2RespData::next_page_token),
        )?;
        Ok(Some(response))
    }
}
