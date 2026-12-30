//! Agent v1 file uploads, sessions, input events and message snapshots.

use serde::{Deserialize, Serialize};

use crate::JsonValue;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{RestRequest, validate_path_id, validate_user_json};

mod file;
mod history;
mod stream;

pub use file::{CreateFileReqBody, CreateFileResp, CreateFileRespData};
pub use history::{
    DeleteSessionResp, GetSessionResp, HistoryOrder, HistoryQuery, ListSessionIterator,
    ListSessionMessageIterator, ListSessionMessageResp, ListSessionMessageRespData,
    ListSessionResp, ListSessionRespData, ModifySessionResp, Session, SessionData,
};
pub use stream::{ReplyStream, StreamEvent, StreamOptions};

/// A failed Agent exchange. No conversation content or cursor is retained.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AgentFailure {
    /// The server returned a non-success HTTP status.
    #[error("unexpected HTTP status")]
    HttpStatus,
    /// The server did not open an SSE response.
    #[error("expected text/event-stream")]
    MediaType,
    /// A successful JSON response did not match the contract.
    #[error("invalid response data")]
    InvalidData,
    /// The response body ended with a transport error.
    #[error("failed to read response body")]
    Read,
    /// Opening the stream exceeded its deadline.
    #[error("stream open timeout")]
    OpenTimeout,
    /// A pending body read received no data before its deadline.
    #[error("stream idle timeout")]
    IdleTimeout,
    /// The deadline for the entire stream elapsed.
    #[error("stream total timeout")]
    TotalTimeout,
    /// An SSE block exceeded the configured byte limit.
    #[error("stream event too large")]
    EventTooLarge,
}

impl AgentFailure {
    pub(crate) fn error(self, response: Option<&ApiResp>) -> LarkError {
        LarkError::Agent {
            reason: self,
            status: response.map(|r| r.status_code),
            log_id: response.and_then(ApiResp::diagnostic_id).map(str::to_owned),
        }
    }
}

/// Agent resources available to an authorized user.
pub struct V1<'a> {
    /// Upload files for use in messages.
    pub file: FileResource<'a>,
    /// Create, inspect, rename and archive conversations.
    pub session: SessionResource<'a>,
    /// Submit input and read replies.
    pub session_event: SessionEventResource<'a>,
    /// Read message history and individual messages.
    pub session_message: SessionMessageResource<'a>,
}

impl<'a> V1<'a> {
    /// Use the client's transport and authentication configuration.
    pub fn new(config: &'a Config) -> Self {
        Self {
            file: FileResource { config },
            session: SessionResource { config },
            session_event: SessionEventResource { config },
            session_message: SessionMessageResource { config },
        }
    }
}

/// Agent file uploads.
pub struct FileResource<'a> {
    config: &'a Config,
}

/// Session creation, history and management.
pub struct SessionResource<'a> {
    config: &'a Config,
}

/// Session input and streaming replies.
pub struct SessionEventResource<'a> {
    config: &'a Config,
}

/// Message history and snapshots.
pub struct SessionMessageResource<'a> {
    config: &'a Config,
}

/// One user action. Content blocks carry their own wire discriminators.
#[derive(Clone, Serialize)]
#[serde(tag = "type")]
#[non_exhaustive]
pub enum Event {
    /// Send a query with one or more content blocks.
    #[serde(rename = "user.message")]
    Message {
        /// Ordered blocks, including any service-defined extensions.
        contents: Vec<JsonValue>,
    },
    /// Request interruption of an assistant reply.
    #[serde(rename = "user.interrupt")]
    Interrupt {
        /// Assistant message ID.
        message_id: String,
    },
}
redacted_debug!(Event);

impl Event {
    /// Construct a single explicitly typed text block.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Message {
            contents: vec![serde_json::json!({"type":"text","text":text.into()}).into()],
        }
    }

    /// Interrupt generation using an assistant message ID.
    pub fn interrupt(assistant_message_id: impl Into<String>) -> Self {
        Self::Interrupt {
            message_id: assistant_message_id.into(),
        }
    }
}

fn validate_events(uuid: &str, events: &[Event]) -> Result<(), LarkError> {
    if uuid.trim().is_empty() {
        return Err(LarkError::IllegalParam(
            "a nonblank uuid is required".into(),
        ));
    }
    for event in events {
        match event {
            Event::Message { contents } if contents.is_empty() => {
                return Err(LarkError::IllegalParam("empty message contents".into()));
            }
            Event::Interrupt { message_id } if message_id.trim().is_empty() => {
                return Err(LarkError::IllegalParam(
                    "missing assistant message ID".into(),
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Create a session, optionally starting a first turn.
#[derive(Clone, Serialize)]
#[must_use]
pub struct CreateSessionReqBody {
    uuid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    initial_events: Option<Vec<Event>>,
}
redacted_debug!(CreateSessionReqBody);

impl CreateSessionReqBody {
    /// Supply a distinct idempotency key per logical creation.
    pub fn new(uuid: impl Into<String>) -> Self {
        Self {
            uuid: uuid.into(),
            name: None,
            initial_events: None,
        }
    }

    /// Set the display name. When omitted the service can derive it.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// An omitted or empty batch creates an empty session.
    pub fn initial_events(mut self, events: Vec<Event>) -> Self {
        self.initial_events = Some(events);
        self
    }
}

/// One submission to an existing session.
#[derive(Clone, Serialize)]
pub struct CreateSessionEventReqBody {
    uuid: String,
    events: Vec<Event>,
}
redacted_debug!(CreateSessionEventReqBody);

impl CreateSessionEventReqBody {
    /// Supply a distinct idempotency key per logical batch.
    pub fn new(uuid: impl Into<String>, events: Vec<Event>) -> Self {
        Self {
            uuid: uuid.into(),
            events,
        }
    }
}

/// State returned by a message snapshot.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum MessageStatus {
    /// Generation is ongoing.
    InProgress,
    /// The reply completed.
    Completed,
    /// Generation failed.
    Failed,
    /// Generation was cancelled.
    Cancelled,
    /// An unrecognized wire value, preserved verbatim.
    #[serde(untagged)]
    Unknown(String),
}

/// A user query or assistant reply.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct Message {
    /// Message ID.
    pub id: Option<String>,
    /// Owning session.
    pub session_id: Option<String>,
    /// Sender role, such as user or assistant.
    pub role: Option<String>,
    /// State at the time of this read.
    pub status: Option<MessageStatus>,
    /// Creation timestamp.
    pub created_at: Option<String>,
    /// Last update timestamp.
    pub updated_at: Option<String>,
    /// Finalized blocks, in sequence order. Includes new item kinds.
    pub items: Option<Vec<JsonValue>>,
    /// For an assistant reply, the originating query message ID.
    pub reply_id: Option<String>,
}
redacted_debug!(Message);

/// Session metadata returned immediately after creation.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateSessionRespData {
    /// New session ID.
    pub id: Option<String>,
    /// Display name.
    pub name: Option<String>,
    /// Session state, typically idle or in_progress.
    pub status: Option<String>,
    /// Creation timestamp in UTC.
    pub created_at: Option<String>,
    /// Last update timestamp in UTC.
    pub updated_at: Option<String>,
    /// Initial user queries accepted by the service.
    pub messages: Option<Vec<Message>>,
}
redacted_debug!(CreateSessionRespData);
impl_resp!(CreateSessionResp, CreateSessionRespData, redacted);

/// Submission result. Acceptance does not imply completion.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateSessionEventRespData {
    /// New user queries or interrupted assistant snapshots.
    pub messages: Option<Vec<Message>>,
}
redacted_debug!(CreateSessionEventRespData);
impl_resp!(CreateSessionEventResp, CreateSessionEventRespData, redacted);

/// Result of one message lookup.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct GetSessionMessageRespData {
    /// Current message snapshot, if supplied.
    pub message: Option<Message>,
}
redacted_debug!(GetSessionMessageRespData);
impl_resp!(GetSessionMessageResp, GetSessionMessageRespData, redacted);

impl SessionResource<'_> {
    /// Create once with a user token and `doubao:session:write`. No automatic replay.
    pub async fn create(
        &self,
        body: &CreateSessionReqBody,
        option: &RequestOption,
    ) -> Result<CreateSessionResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_events(
            &body.uuid,
            body.initial_events.as_deref().unwrap_or_default(),
        )?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/agent/v1/sessions",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_response()
        .await
    }
}

impl SessionEventResource<'_> {
    /// Submit once with a user token and `doubao:session.event:write`. No automatic replay.
    pub async fn create(
        &self,
        session_id: &str,
        body: &CreateSessionEventReqBody,
        option: &RequestOption,
    ) -> Result<CreateSessionEventResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        if body.events.is_empty() {
            return Err(LarkError::IllegalParam("empty event batch".into()));
        }
        validate_events(&body.uuid, &body.events)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/agent/v1/sessions/:session_id/events",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .path_param("session_id", session_id)
        .json_body(body)?
        .send_response()
        .await
    }
}

impl SessionMessageResource<'_> {
    /// Read once with a user token and `doubao:session.message:read`. Standard transport
    /// retries apply. The SDK does not poll for a terminal state.
    pub async fn get(
        &self,
        session_id: &str,
        message_id: &str,
        option: &RequestOption,
    ) -> Result<GetSessionMessageResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        validate_path_id("message_id", message_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/agent/v1/sessions/:session_id/messages/:message_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("session_id", session_id)
        .path_param("message_id", message_id)
        .send_response()
        .await
    }
}
