//! Session management and paginated Agent conversation history.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::{Message, SessionMessageResource, SessionResource};
use crate::JsonValue;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    PageIteratorState, PageQuery, RestRequest, impl_page_iterator_controls, page_iterator_next,
    validate_path_id, validate_user_json,
};

/// Session metadata. Session state and individual message status are independent.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct Session {
    /// Session identifier.
    pub id: Option<String>,
    /// Display name, which can be empty.
    pub name: Option<String>,
    /// Current state, including `idle`, `in_progress`, `failed` or `requires_action`.
    pub status: Option<String>,
    /// UTC creation time in ISO 8601 format.
    pub created_at: Option<String>,
    /// UTC last update time in ISO 8601 format.
    pub updated_at: Option<String>,
}
redacted_debug!(Session);

/// Session returned by a lookup or rename.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SessionData {
    /// Current metadata under the response's `session` key.
    pub session: Option<Session>,
}
redacted_debug!(SessionData);
impl_resp!(GetSessionResp, SessionData, redacted);
impl_resp!(ModifySessionResp, SessionData, redacted);
impl_resp!(DeleteSessionResp, JsonValue, redacted);

/// A page of sessions created by the app for the current user.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ListSessionRespData {
    /// Sessions in descending update order.
    pub sessions: Option<Vec<Session>>,
    /// Whether the server has another page.
    pub has_more: Option<bool>,
    /// Opaque continuation for the next session page.
    pub page_token: Option<String>,
}
redacted_debug!(ListSessionRespData);
impl_resp!(ListSessionResp, ListSessionRespData, redacted);

/// A page of messages. A user query and its reply count as separate messages.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ListSessionMessageRespData {
    /// Messages in server order. In-progress replies contain only finalized items.
    pub messages: Option<Vec<Message>>,
    /// Whether the server has another page.
    pub has_more: Option<bool>,
    /// Opaque continuation for the next message page.
    pub page_token: Option<String>,
}
redacted_debug!(ListSessionMessageRespData);
impl_resp!(ListSessionMessageResp, ListSessionMessageRespData, redacted);

/// Sort direction for Agent history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryOrder {
    /// Oldest messages first. Only supported for messages.
    Asc,
    /// Most recently updated sessions or newest messages first.
    Desc,
}

impl HistoryOrder {
    fn as_str(self) -> &'static str {
        match self {
            Self::Asc => "asc",
            Self::Desc => "desc",
        }
    }
}

/// Optional parameters for session and message lists.
#[derive(Clone, Copy, Default)]
#[must_use]
pub struct HistoryQuery<'a> {
    page: PageQuery<'a>,
    order: Option<HistoryOrder>,
}

impl fmt::Debug for HistoryQuery<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HistoryQuery").finish_non_exhaustive()
    }
}

impl<'a> HistoryQuery<'a> {
    /// Omit all parameters. The server defaults to 20 results, newest first.
    pub fn new() -> Self {
        Self::default()
    }

    /// Request 1 to 100 entries per page.
    pub fn page_size(mut self, size: i32) -> Self {
        self.page.page_size = Some(size);
        self
    }

    /// Resume with the exact token from a previous page, distinct from an SSE event ID.
    pub fn page_token(mut self, token: &'a str) -> Self {
        self.page.page_token = Some(token);
        self
    }

    /// Set message creation order or explicitly request descending session update order.
    pub fn order(mut self, order: HistoryOrder) -> Self {
        self.order = Some(order);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self
            .page
            .page_size
            .is_some_and(|size| !(1..=100).contains(&size))
        {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 100",
            ));
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct Rename<'a> {
    name: &'a str,
}

impl<'a> SessionResource<'a> {
    /// Read one session with a user token. Standard read retries apply.
    pub async fn get(
        &self,
        session_id: &str,
        option: &RequestOption,
    ) -> Result<GetSessionResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/agent/v1/sessions/:session_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("session_id", session_id)
        .send_response()
        .await
    }

    /// Read one page of sessions with a user token. Standard read retries apply.
    pub async fn list(
        &self,
        query: &HistoryQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListSessionResp, LarkError> {
        validate_user_json(self.config, option)?;
        query.validate()?;
        if query.order == Some(HistoryOrder::Asc) {
            return Err(LarkError::unsupported(
                "sort",
                "sessions support descending order only",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/agent/v1/sessions",
            vec![AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .query("order", query.order.map(HistoryOrder::as_str))
        .send_response()
        .await
    }

    /// Traverse sessions lazily with the same user, page size and ordering.
    pub fn list_by_iterator<'b>(
        &self,
        query: HistoryQuery<'b>,
        option: &'b RequestOption,
    ) -> ListSessionIterator<'b>
    where
        'a: 'b,
    {
        ListSessionIterator {
            resource: SessionResource {
                config: self.config,
            },
            option,
            query,
            state: PageIteratorState::default()
                .with_page_token(query.page.page_token.map(str::to_owned)),
        }
    }

    /// Rename a session with a user token. An empty name clears it.
    /// The SDK sends the PATCH at most once. Check the name after a timeout.
    pub async fn modify(
        &self,
        session_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<ModifySessionResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/agent/v1/sessions/:session_id",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .path_param("session_id", session_id)
        .json_body(&Rename { name })?
        .send_response()
        .await
    }

    /// Archive a session with a user token, sending at most one DELETE.
    /// Archived sessions disappear from lists and dependent calls can return code 404001.
    pub async fn delete(
        &self,
        session_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteSessionResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/agent/v1/sessions/:session_id",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .path_param("session_id", session_id)
        .send_response()
        .await
    }
}

impl<'a> SessionMessageResource<'a> {
    /// Read one page of message history with a user token. Standard read retries apply.
    pub async fn list(
        &self,
        session_id: &str,
        query: &HistoryQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListSessionMessageResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        query.validate()?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/agent/v1/sessions/:session_id/messages",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("session_id", session_id)
        .page_query(query.page)
        .query("order", query.order.map(HistoryOrder::as_str))
        .send_response()
        .await
    }

    /// Traverse messages lazily with the same session, user, page size and ordering.
    pub fn list_by_iterator<'b>(
        &self,
        session_id: &'b str,
        query: HistoryQuery<'b>,
        option: &'b RequestOption,
    ) -> ListSessionMessageIterator<'b>
    where
        'a: 'b,
    {
        ListSessionMessageIterator {
            resource: SessionMessageResource {
                config: self.config,
            },
            session_id,
            option,
            query,
            state: PageIteratorState::default()
                .with_page_token(query.page.page_token.map(str::to_owned)),
        }
    }
}

/// Lazy session history. The limit counts sessions across pages.
#[must_use]
pub struct ListSessionIterator<'a> {
    resource: SessionResource<'a>,
    option: &'a RequestOption,
    query: HistoryQuery<'a>,
    state: PageIteratorState<Session>,
}
impl_page_iterator_controls!(ListSessionIterator);

impl ListSessionIterator<'_> {
    /// Return the next session, fetching a page only when needed.
    pub async fn next(&mut self) -> Result<Option<Session>, LarkError> {
        page_iterator_next!(self.state, token, {
            let mut query = self.query;
            query.page.page_token = token;
            let data = self
                .resource
                .list(&query, self.option)
                .await?
                .data
                .unwrap_or_default();
            Ok((data.sessions, data.page_token, data.has_more))
        })
    }
}

/// Lazy message history. The limit counts individual messages across pages.
#[must_use]
pub struct ListSessionMessageIterator<'a> {
    resource: SessionMessageResource<'a>,
    session_id: &'a str,
    option: &'a RequestOption,
    query: HistoryQuery<'a>,
    state: PageIteratorState<Message>,
}
impl_page_iterator_controls!(ListSessionMessageIterator);

impl ListSessionMessageIterator<'_> {
    /// Return the next message, fetching a page only when needed.
    pub async fn next(&mut self) -> Result<Option<Message>, LarkError> {
        page_iterator_next!(self.state, token, {
            let mut query = self.query;
            query.page.page_token = token;
            let data = self
                .resource
                .list(self.session_id, &query, self.option)
                .await?
                .data
                .unwrap_or_default();
            Ok((data.messages, data.page_token, data.has_more))
        })
    }
}
