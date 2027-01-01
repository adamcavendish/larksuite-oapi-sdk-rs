//! Coworker v1 request bodies and reply models.

use serde::{Deserialize, Serialize};

use crate::error::LarkError;

fn validate_token(token: Option<&str>) -> Result<(), LarkError> {
    if token.is_some_and(|token| !token.is_ascii() || token.len() > 64) {
        return Err(LarkError::out_of_range(
            "client_token",
            "client_token must contain at most 64 ASCII characters",
        ));
    }
    Ok(())
}

/// Create an empty session with an AI coworker.
#[derive(Clone, Default, Serialize)]
#[must_use]
pub struct CreateAgentEmployeeSessionReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    client_token: Option<String>,
}
redacted_debug!(CreateAgentEmployeeSessionReqBody);

impl CreateAgentEmployeeSessionReqBody {
    /// Without a token each successful call creates a new session.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set a case-sensitive idempotency key unique to this creation and coworker.
    pub fn client_token(mut self, token: impl Into<String>) -> Self {
        self.client_token = Some(token.into());
        self
    }

    pub(super) fn validate(&self) -> Result<(), LarkError> {
        validate_token(self.client_token.as_deref())
    }
}

/// A user-supplied text block.
#[derive(Clone, Serialize)]
pub struct InputBlock {
    #[serde(rename = "type")]
    kind: &'static str,
    text: String,
}
redacted_debug!(InputBlock);

impl InputBlock {
    /// Create a plain-text block.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            kind: "text",
            text: text.into(),
        }
    }
}

/// One user message, optionally deduplicated by the platform.
#[derive(Clone, Serialize)]
#[must_use]
pub struct CreateSessionMessageReqBody {
    content_blocks: Vec<InputBlock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    client_token: Option<String>,
}
redacted_debug!(CreateSessionMessageReqBody);

impl CreateSessionMessageReqBody {
    /// Supply 1 to 1,000 ordered blocks. The server skips blank blocks and joins
    /// remaining blocks with newlines, up to 20,000 Unicode scalar values.
    pub fn new(content_blocks: Vec<InputBlock>) -> Self {
        Self {
            content_blocks,
            client_token: None,
        }
    }

    /// Set a case-sensitive idempotency key unique to this logical submission.
    pub fn client_token(mut self, token: impl Into<String>) -> Self {
        self.client_token = Some(token.into());
        self
    }

    pub(super) fn validate(&self) -> Result<(), LarkError> {
        validate_token(self.client_token.as_deref())?;
        if !(1..=1000).contains(&self.content_blocks.len()) {
            return Err(LarkError::out_of_range(
                "blocks",
                "expected 1 to 1000 content blocks",
            ));
        }
        let mut length = 0;
        for block in &self.content_blocks {
            if !block.text.trim().is_empty() {
                length += usize::from(length > 0) + block.text.chars().count();
            }
        }
        if !(1..=20_000).contains(&length) {
            return Err(LarkError::out_of_range(
                "blocks",
                "expected 1 to 20000 characters after joining nonblank blocks",
            ));
        }
        Ok(())
    }
}

/// A cumulative text or task snapshot.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct ContentBlock {
    /// Block type, such as `text` or `task`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Stable identifier within the message.
    pub id: Option<String>,
    /// Block status, independent of overall message status.
    pub status: Option<String>,
    /// Task title.
    pub title: Option<String>,
    /// Task summary or failure reason.
    pub detail: Option<String>,
    /// Cumulative text at the time of this read.
    pub text: Option<String>,
}
redacted_debug!(ContentBlock);

/// One change to a reply. Append text by block ID and replace task blocks.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct EventBlock {
    /// Block type, such as `text` or `task`.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Stable identifier within the message.
    pub id: Option<String>,
    /// Block status, independent of overall message status.
    pub status: Option<String>,
    /// Task title.
    pub title: Option<String>,
    /// Task summary or failure reason.
    pub detail: Option<String>,
    /// Newly generated text only.
    pub delta: Option<String>,
}
redacted_debug!(EventBlock);

/// Generation failure reported inside a successful API response.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct ReplyError {
    /// Reply-specific failure code.
    pub code: Option<i64>,
    /// Reason for failure.
    pub message: Option<String>,
}
redacted_debug!(ReplyError);

/// A user message or an assistant snapshot.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct Message {
    /// Message identifier.
    pub message_id: Option<String>,
    /// Sender, normally `user` or `assistant`.
    pub role: Option<String>,
    /// Overall status, including `pending`, `running`, `succeeded` and `failed`.
    pub status: Option<String>,
    /// Ordered blocks generated so far.
    pub content_blocks: Option<Vec<ContentBlock>>,
    /// Creation time in Unix milliseconds.
    pub create_time: Option<i64>,
    /// Generation failure, if present.
    pub error: Option<ReplyError>,
}
redacted_debug!(Message);
impl_resp!(GetSessionMessageResp, Message, redacted);

/// A single incremental update for an assistant message.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct ReplyEvent {
    /// Message identifier.
    pub message_id: Option<String>,
    /// Sender role.
    pub role: Option<String>,
    /// Overall reply status.
    pub status: Option<String>,
    /// Ordered block updates.
    pub content_blocks: Option<Vec<EventBlock>>,
    /// Message creation time in Unix milliseconds.
    pub create_time: Option<i64>,
    /// Generation failure, if present.
    pub error: Option<ReplyError>,
    /// Opaque resume point within this reply.
    pub event_id: Option<String>,
}
redacted_debug!(ReplyEvent);

/// Session metadata in descending update order.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct Session {
    /// Session identifier.
    pub session_id: Option<String>,
    /// Most recent update in Unix milliseconds.
    pub update_time: Option<i64>,
    /// Most recent visible message when requested.
    pub last_message: Option<Message>,
}
redacted_debug!(Session);

/// Session creation result.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateAgentEmployeeSessionRespData {
    /// New session identifier.
    pub session_id: Option<String>,
}
redacted_debug!(CreateAgentEmployeeSessionRespData);
impl_resp!(
    CreateAgentEmployeeSessionResp,
    CreateAgentEmployeeSessionRespData,
    redacted
);

/// A page of visible sessions.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ListAgentEmployeeSessionRespData {
    /// Sessions ordered by most recent update first.
    pub sessions: Option<Vec<Session>>,
    /// Whether the server has another page.
    pub has_more: Option<bool>,
    /// Opaque continuation for the next page.
    pub page_token: Option<String>,
}
redacted_debug!(ListAgentEmployeeSessionRespData);
impl_resp!(
    ListAgentEmployeeSessionResp,
    ListAgentEmployeeSessionRespData,
    redacted
);

/// Submission result. The assistant reply may still be pending.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateSessionMessageRespData {
    /// User message followed by assistant snapshot.
    pub messages: Option<Vec<Message>>,
}
redacted_debug!(CreateSessionMessageRespData);
impl_resp!(
    CreateSessionMessageResp,
    CreateSessionMessageRespData,
    redacted
);

/// A page of conversation history.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ListSessionMessageRespData {
    /// Messages ordered newest first.
    pub messages: Option<Vec<Message>>,
    /// Whether the server has another page.
    pub has_more: Option<bool>,
    /// Opaque continuation for the next page.
    pub page_token: Option<String>,
}
redacted_debug!(ListSessionMessageRespData);
impl_resp!(ListSessionMessageResp, ListSessionMessageRespData, redacted);

/// One batch of reply updates.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct EventsSessionMessageRespData {
    /// Updates in event order.
    pub events: Option<Vec<ReplyEvent>>,
}
redacted_debug!(EventsSessionMessageRespData);
impl_resp!(
    EventsSessionMessageResp,
    EventsSessionMessageRespData,
    redacted
);
