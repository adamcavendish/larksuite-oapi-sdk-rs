//! One HTTP response, decoded incrementally without background tasks.

use std::time::Duration;

use bytes::{Buf, Bytes};
use http::header::{ACCEPT, CONTENT_TYPE, HeaderValue};
use tokio::time::{Instant, timeout_at};

use super::{AgentFailure, SessionEventResource};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{RestRequest, validate_path_id, validate_user_json};
use crate::transport::{SensitiveResource, StreamBody, StreamResp};

mod parser;
use parser::Parser;

/// Per-connection limits and an optional explicit resume point.
#[derive(Clone)]
#[non_exhaustive]
pub struct StreamOptions {
    /// Maximum wait for response headers (default 10 seconds).
    pub open_timeout: Duration,
    /// Maximum wait for each body read (default 60 seconds).
    pub idle_timeout: Duration,
    /// Deadline from the start of opening, including consumer time (default 180 seconds).
    pub total_timeout: Duration,
    /// Maximum bytes per SSE block, counting CRLF as one byte (default 1 MiB).
    pub max_event_bytes: usize,
    /// Full Last-Event-ID. An empty value starts without a cursor.
    pub last_event_id: String,
}
redacted_debug!(StreamOptions);

impl Default for StreamOptions {
    fn default() -> Self {
        Self {
            open_timeout: Duration::from_secs(10),
            idle_timeout: Duration::from_secs(60),
            total_timeout: Duration::from_secs(180),
            max_event_bytes: 1024 * 1024,
            last_event_id: String::new(),
        }
    }
}

/// One complete event. The application interprets the data and any business failures.
#[derive(Clone)]
#[non_exhaustive]
pub struct StreamEvent {
    /// Event name, defaulting to `message`.
    pub event: String,
    /// Data lines joined by a single newline.
    pub data: String,
    /// ID explicitly present in this block. An empty ID resets the checkpoint.
    pub id: Option<String>,
}
redacted_debug!(StreamEvent);

/// An open Agent or Coworker reply. Drop it or call [Self::close] to stop receiving.
#[must_use]
pub struct ReplyStream {
    response: ApiResp,
    body: Option<StreamBody>,
    pending: Bytes,
    parser: Parser,
    deadline: Instant,
    idle_timeout: Duration,
}
redacted_debug!(ReplyStream);

impl SessionEventResource<'_> {
    /// Open one reply with a user token and `doubao:session.event:read`.
    /// Use the user query ID returned by submission. No redirect, retry or reconnect.
    pub async fn stream(
        &self,
        session_id: &str,
        query_message_id: &str,
        options: &StreamOptions,
        option: &RequestOption,
    ) -> Result<ReplyStream, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("session_id", session_id)?;
        validate_path_id("message_id", query_message_id)?;
        let request = options.request_option(self.config, option)?;
        let request = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/agent/v1/sessions/:session_id/events/:message_id",
            vec![AccessTokenType::User],
            &request,
        )
        .path_param("session_id", session_id)
        .path_param("message_id", query_message_id);
        ReplyStream::open(request, options, SensitiveResource::AGENT_EVENTS).await
    }
}

impl StreamOptions {
    pub(crate) fn request_option(
        &self,
        config: &Config,
        option: &RequestOption,
    ) -> Result<RequestOption, LarkError> {
        let mut request = option.clone();
        let headers = request.headers.get_or_insert_default();
        if config.default_headers().contains_key("last-event-id")
            || headers.contains_key("last-event-id")
        {
            return Err(LarkError::conflict(
                "Last-Event-ID",
                "set Last-Event-ID only through StreamOptions",
            ));
        }
        headers.insert(ACCEPT, HeaderValue::from_static("text/event-stream"));
        let cursor = &self.last_event_id;
        if !cursor.is_empty() {
            let mut value = HeaderValue::from_bytes(cursor.as_bytes())
                .ok()
                .filter(|_| cursor.len() <= 8192)
                .ok_or_else(|| LarkError::invalid_parameter("Last-Event-ID"))?;
            value.set_sensitive(true);
            headers.insert("last-event-id", value);
        }
        Ok(request)
    }
}

impl ReplyStream {
    pub(crate) async fn open(
        request: RestRequest<'_>,
        options: &StreamOptions,
        resource: SensitiveResource,
    ) -> Result<Self, LarkError> {
        if options.max_event_bytes == 0
            || options.open_timeout.is_zero()
            || options.idle_timeout.is_zero()
            || options.total_timeout.is_zero()
        {
            return Err(LarkError::out_of_range(
                "limits",
                "stream limits must be positive",
            ));
        }
        let start = Instant::now();
        let deadline = start
            .checked_add(options.total_timeout)
            .ok_or_else(|| LarkError::out_of_range("total_timeout", "invalid total timeout"))?;
        let open = async {
            let response = request.without_replay().send_event_stream().await?;
            check_response(response, resource).await
        };
        let wait = options.open_timeout.min(options.total_timeout);
        let StreamResp { api_resp, body } =
            timeout_at(start + wait, open).await.map_err(|_| {
                if wait == options.total_timeout {
                    AgentFailure::TotalTimeout
                } else {
                    AgentFailure::OpenTimeout
                }
                .error(None)
            })??;
        Ok(ReplyStream {
            response: api_resp,
            body: Some(body),
            pending: Bytes::new(),
            parser: Parser::new(options.max_event_bytes, options.last_event_id.clone()),
            deadline,
            idle_timeout: options.idle_timeout,
        })
    }
}

async fn check_response(
    mut response: StreamResp,
    resource: SensitiveResource,
) -> Result<StreamResp, LarkError> {
    let api = &mut response.api_resp;
    let mut types = api.header.get_all(CONTENT_TYPE).iter();
    let media = types
        .next()
        .filter(|_| types.next().is_none())
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<mime::Mime>().ok());
    let kind = media.as_ref().map(mime::Mime::essence_str);
    let success = (200..300).contains(&api.status_code);
    if success && kind == Some("text/event-stream") {
        return Ok(response);
    }
    // The platform can reject the token in an HTTP 200 JSON envelope.
    if kind == Some("application/json") {
        const LIMIT: usize = 64 * 1024;
        while let Some(chunk) = response
            .body
            .next_chunk()
            .await
            .map_err(|_| AgentFailure::Read.error(Some(api)))?
        {
            if chunk.len() > LIMIT - api.raw_body.len() {
                return Err(AgentFailure::InvalidData.error(Some(api)));
            }
            api.raw_body.extend_from_slice(&chunk);
        }
        if let Err(error @ LarkError::Api(_)) =
            api.decode_json_for::<serde::de::IgnoredAny>(Some(resource))
        {
            return Err(error);
        }
    }
    let reason = if success {
        AgentFailure::MediaType
    } else {
        AgentFailure::HttpStatus
    };
    Err(reason.error(Some(api)))
}

impl ReplyStream {
    /// Read the next complete event. EOF, close and read failures are terminal.
    /// Cancelling a pending read preserves partial data for the next call.
    pub async fn next_event(&mut self) -> Result<Option<StreamEvent>, LarkError> {
        let result = self.read_event().await;
        if !matches!(result, Ok(Some(_))) {
            self.close();
        }
        result.map_err(|reason| reason.error(Some(&self.response)))
    }

    async fn read_event(&mut self) -> Result<Option<StreamEvent>, AgentFailure> {
        let Some(body) = self.body.as_mut() else {
            return Ok(None);
        };
        loop {
            if Instant::now() >= self.deadline {
                return Err(AgentFailure::TotalTimeout);
            }
            while self.pending.has_remaining() {
                if let Some(event) = self.parser.push(self.pending.get_u8())? {
                    return Ok(Some(event));
                }
            }
            let now = Instant::now();
            let remaining = self.deadline.saturating_duration_since(now);
            let wait = remaining.min(self.idle_timeout);
            let chunk = timeout_at(now + wait, body.next_chunk())
                .await
                .map_err(|_| {
                    if wait == remaining {
                        AgentFailure::TotalTimeout
                    } else {
                        AgentFailure::IdleTimeout
                    }
                })?
                .map_err(|_| AgentFailure::Read)?;
            let Some(chunk) = chunk else { return Ok(None) };
            self.pending = chunk;
        }
    }

    /// Current protocol cursor including ID-only blocks. Empty means reset.
    /// Only persist it after successfully handling the corresponding event.
    pub fn last_event_id(&self) -> &str {
        &self.parser.cursor
    }

    /// Most recent valid server retry hint. No automatic retry is performed.
    pub fn retry(&self) -> Option<Duration> {
        self.parser.retry
    }

    /// Stop receiving immediately. This does not interrupt generation.
    pub fn close(&mut self) {
        self.body = None;
        self.pending = Bytes::new();
    }
}
