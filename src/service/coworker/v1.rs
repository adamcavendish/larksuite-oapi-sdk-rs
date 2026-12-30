//! Coworker v1 conversations with user or tenant access tokens.

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    PageIteratorState, RestRequest, impl_page_iterator_controls, page_iterator_next,
    validate_path_id, validate_user_or_tenant_json,
};
use crate::transport::SensitiveResource;

mod models;

pub use crate::service::agent::{AgentFailure, ReplyStream, StreamEvent, StreamOptions};
pub use crate::service::common::PageQuery;
pub use models::{
    ContentBlock, CreateAgentEmployeeSessionReqBody, CreateAgentEmployeeSessionResp,
    CreateAgentEmployeeSessionRespData, CreateSessionMessageReqBody, CreateSessionMessageResp,
    CreateSessionMessageRespData, EventBlock, EventsSessionMessageResp,
    EventsSessionMessageRespData, GetSessionMessageResp, InputBlock, ListAgentEmployeeSessionResp,
    ListAgentEmployeeSessionRespData, ListSessionMessageResp, ListSessionMessageRespData, Message,
    ReplyError, ReplyEvent, Session,
};

/// AI coworker resources.
pub struct V1<'a> {
    /// Start conversations and list visible sessions for a coworker.
    pub agent_employee_session: AgentEmployeeSessionResource<'a>,
    /// Submit messages and read replies.
    pub session_message: SessionMessageResource<'a>,
}

impl<'a> V1<'a> {
    /// Use the client's transport and authentication configuration.
    pub fn new(config: &'a Config) -> Self {
        Self {
            agent_employee_session: AgentEmployeeSessionResource { config },
            session_message: SessionMessageResource { config },
        }
    }
}

/// Sessions belonging to an AI coworker.
pub struct AgentEmployeeSessionResource<'a> {
    config: &'a Config,
}

impl<'a> AgentEmployeeSessionResource<'a> {
    /// Start an empty session. No automatic replay, even with a client token.
    pub async fn create(
        &self,
        agent_employee_id: &str,
        body: &CreateAgentEmployeeSessionReqBody,
        option: &RequestOption,
    ) -> Result<CreateAgentEmployeeSessionResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("agent_employee_id", agent_employee_id)?;
        body.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/coworker/v1/agent_employees/:agent_employee_id/sessions",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .path_param("agent_employee_id", agent_employee_id)
        .json_body(body)?
        .send_response()
        .await
    }

    /// Read one page, most recently updated first. Last messages are omitted by default.
    pub async fn list(
        &self,
        agent_employee_id: &str,
        page: PageQuery<'_>,
        include_last_message: Option<bool>,
        option: &RequestOption,
    ) -> Result<ListAgentEmployeeSessionResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("agent_employee_id", agent_employee_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/coworker/v1/agent_employees/:agent_employee_id/sessions",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("agent_employee_id", agent_employee_id)
        .page_query(page)
        .query("include_last_message", include_last_message)
        .send_response()
        .await
    }

    /// Traverse sessions lazily, preserving the requested last-message projection.
    pub fn list_by_iterator<'b>(
        &self,
        agent_employee_id: &'b str,
        page: PageQuery<'_>,
        include_last_message: Option<bool>,
        option: &'b RequestOption,
    ) -> ListAgentEmployeeSessionIterator<'b>
    where
        'a: 'b,
    {
        ListAgentEmployeeSessionIterator {
            resource: AgentEmployeeSessionResource {
                config: self.config,
            },
            agent_employee_id,
            page_size: page.page_size,
            include_last_message,
            option,
            state: PageIteratorState::default().with_page_token(page.page_token.map(str::to_owned)),
        }
    }
}

/// Session message creation, snapshots, history and incremental replies.
pub struct SessionMessageResource<'a> {
    config: &'a Config,
}

impl<'a> SessionMessageResource<'a> {
    /// Submit once. Use the returned assistant message ID for events or streaming.
    pub async fn create(
        &self,
        session_id: &str,
        body: &CreateSessionMessageReqBody,
        option: &RequestOption,
    ) -> Result<CreateSessionMessageResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        body.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/coworker/v1/sessions/:session_id/messages",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .path_param("session_id", session_id)
        .json_body(body)?
        .send_response()
        .await
    }

    /// Read one cumulative snapshot of a user message or assistant reply.
    pub async fn get(
        &self,
        session_id: &str,
        message_id: &str,
        option: &RequestOption,
    ) -> Result<GetSessionMessageResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        validate_path_id("message_id", message_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/coworker/v1/sessions/:session_id/messages/:message_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("session_id", session_id)
        .path_param("message_id", message_id)
        .send_response()
        .await
    }

    /// Read one page of messages, newest first.
    pub async fn list(
        &self,
        session_id: &str,
        page: PageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListSessionMessageResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/coworker/v1/sessions/:session_id/messages",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("session_id", session_id)
        .page_query(page)
        .send_response()
        .await
    }

    /// Traverse messages lazily, starting at the supplied page token.
    pub fn list_by_iterator<'b>(
        &self,
        session_id: &'b str,
        page: PageQuery<'_>,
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
            page_size: page.page_size,
            option,
            state: PageIteratorState::default().with_page_token(page.page_token.map(str::to_owned)),
        }
    }

    /// Read one JSON batch of incremental updates for an assistant reply.
    pub async fn events(
        &self,
        session_id: &str,
        assistant_message_id: &str,
        option: &RequestOption,
    ) -> Result<EventsSessionMessageResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        validate_path_id("message_id", assistant_message_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/coworker/v1/sessions/:session_id/messages/:message_id/events",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("session_id", session_id)
        .path_param("message_id", assistant_message_id)
        .send_response()
        .await
    }

    /// Open a single SSE connection for an assistant reply. To resume after
    /// processing a batch of events, supply its last event ID in the stream options.
    pub async fn stream(
        &self,
        session_id: &str,
        assistant_message_id: &str,
        options: &StreamOptions,
        option: &RequestOption,
    ) -> Result<ReplyStream, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        validate_path_id("message_id", assistant_message_id)?;
        let request = options.request_option(self.config, option)?;
        let request = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/coworker/v1/sessions/:session_id/messages/:message_id/stream",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            &request,
        )
        .path_param("session_id", session_id)
        .path_param("message_id", assistant_message_id);
        ReplyStream::open(request, options, SensitiveResource::COWORKER_STREAM).await
    }
}

/// Lazy session list. The limit counts individual sessions.
#[must_use]
pub struct ListAgentEmployeeSessionIterator<'a> {
    resource: AgentEmployeeSessionResource<'a>,
    agent_employee_id: &'a str,
    page_size: Option<i32>,
    include_last_message: Option<bool>,
    option: &'a RequestOption,
    state: PageIteratorState<Session>,
}
impl_page_iterator_controls!(ListAgentEmployeeSessionIterator);

impl ListAgentEmployeeSessionIterator<'_> {
    /// Return the next visible session.
    pub async fn next(&mut self) -> Result<Option<Session>, LarkError> {
        page_iterator_next!(self.state, token, {
            let page = PageQuery::from_parts(self.page_size, token);
            let data = self
                .resource
                .list(
                    self.agent_employee_id,
                    page,
                    self.include_last_message,
                    self.option,
                )
                .await?
                .data
                .unwrap_or_default();
            Ok((data.sessions, data.page_token, data.has_more))
        })
    }
}

/// Lazy message history. The limit counts individual messages.
#[must_use]
pub struct ListSessionMessageIterator<'a> {
    resource: SessionMessageResource<'a>,
    session_id: &'a str,
    page_size: Option<i32>,
    option: &'a RequestOption,
    state: PageIteratorState<Message>,
}
impl_page_iterator_controls!(ListSessionMessageIterator);

impl ListSessionMessageIterator<'_> {
    /// Return the next visible message.
    pub async fn next(&mut self) -> Result<Option<Message>, LarkError> {
        page_iterator_next!(self.state, token, {
            let page = PageQuery::from_parts(self.page_size, token);
            let data = self
                .resource
                .list(self.session_id, page, self.option)
                .await?
                .data
                .unwrap_or_default();
            Ok((data.messages, data.page_token, data.has_more))
        })
    }
}
