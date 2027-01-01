//! SDK-owned, comparable failures and redaction-safe diagnostics.

use crate::dpop::DPoPError;
use crate::registration::RegistrationFailure;
use crate::resp::CodeError;
use crate::service::agent::AgentFailure;
use crate::service::im::{MessageContentError, MessageResourceDownloadFailure};
use crate::service::mail::MailAttachmentDownloadFailure;

mod codec;
mod credentials;
mod event;
mod parameter;
mod transport;

pub use codec::{Base64Failure, IoError, JsonCategory, JsonError, JsonPhase};
pub use credentials::{OAuthRejection, TokenError};
pub use event::EventError;
#[cfg(feature = "ws")]
pub use event::{WebSocketFailure, WebSocketOperation};
pub use parameter::{ParameterError, ParameterKind};
pub use transport::{BodyFailure, ConnectionFailure, TimeoutPhase, TransportError};

fn response_diagnostics(status: &Option<u16>, log_id: Option<&str>) -> String {
    let mut context = String::new();
    if let Some(status) = status {
        context.push_str(&format!(" (HTTP {status})"));
    }
    if let Some(id) = log_id.filter(|id| !id.trim().is_empty()) {
        context.push_str(&format!(" (log ID: {id})"));
    }
    context
}

/// What a failed resource write establishes about submission. This is not a
/// decision to replay the write. Reconcile uncertain outcomes with the platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SubmissionState {
    /// A local check, credential lookup or connection setup failed before submission.
    NotSubmitted,
    /// The resource request was rejected by the platform or HTTP endpoint.
    Rejected,
    /// Transmission may have started and the final effect is unknown.
    Unconfirmed,
    /// A success response omitted a required field or contradicted the request.
    InvalidReceipt,
}

/// Why a field in a successful response could not be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ResponseFieldFailure {
    /// The returned value did not have the required format.
    Invalid,
    /// The returned value contradicts an explicit expectation.
    Conflict,
}

/// Errors returned by SDK operations.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum LarkError {
    /// DPoP proof, key-store, clock, or token-binding failure.
    #[error("DPoP proof error: {0}")]
    DPoPProof(#[from] DPoPError),
    /// The token endpoint returned a grant that cannot be bound to the request key.
    #[error("DPoP grant error: {reason}{}", response_diagnostics(.status, .log_id.as_deref()))]
    DPoPGrant {
        /// Why the returned binding could not be used.
        #[source]
        reason: DPoPError,
        /// HTTP status of the grant response.
        status: Option<u16>,
        /// Diagnostic ID, when supplied.
        log_id: Option<String>,
    },
    /// A required parameter is missing or invalid before submission.
    #[error("illegal parameter: {0}")]
    IllegalParam(#[from] ParameterError),
    /// An application-provided card value could not be serialized.
    #[error("failed to serialize card field {field}: {source}")]
    CardSerialization {
        /// Field name without the application data.
        field: &'static str,
        /// Encoding failure without the serializer's error text.
        source: JsonError,
    },
    /// An inbound message body could not be interpreted locally.
    #[error("message content error: {0}")]
    MessageContent(#[from] MessageContentError),
    /// An HTTP exchange failed.
    #[error(transparent)]
    Transport(#[from] TransportError),
    /// A credential lookup failed before the resource request could be submitted.
    #[error("credential lookup failed: {source}")]
    Preflight {
        /// Original SDK failure, possibly from a separate credential request.
        source: Box<LarkError>,
    },
    /// The resource rejected the credential and the replacement lookup failed.
    #[error("credential refresh failed after a resource rejection ({rejection}): {source}")]
    Refresh {
        /// The resource rejection that caused the refresh.
        rejection: Box<CodeError>,
        /// The separate credential failure.
        source: Box<LarkError>,
    },
    /// An earlier attempt could have taken effect even though the last attempt failed.
    #[error("an earlier attempt is unconfirmed: {prior}. Last attempt: {source}")]
    Unconfirmed {
        /// First uncertain failure in this request's attempt budget.
        prior: Box<LarkError>,
        /// Final error for the resource call.
        source: Box<LarkError>,
    },
    /// The Lark API returned a nonzero business code.
    #[error("api error: {0}")]
    Api(#[source] Box<CodeError>),
    /// JSON serialization or deserialization failed.
    #[error(transparent)]
    Json(#[from] JsonError),
    /// An SDK-owned local file or compression operation failed.
    #[error("I/O failed: {0}")]
    Io(#[from] IoError),
    /// A blocking IM file reader stopped before the upload could begin.
    #[cfg(feature = "messaging")]
    #[error("IM upload reader stopped (panicked: {panicked})")]
    UploadReaderStopped {
        /// True for a worker panic, false for cancellation.
        panicked: bool,
    },
    /// Fetching the external URL failed before submitting the IM upload.
    #[cfg(feature = "messaging")]
    #[error("IM upload source request failed: {source}")]
    UploadSourceRequest {
        /// Failure of the external HTTP request, without the source URL.
        source: Box<LarkError>,
    },
    /// A Base64 value could not be decoded.
    #[error("invalid Base64 ({0:?})")]
    InvalidBase64(Base64Failure),
    /// An expected value was absent or null.
    #[error("missing response field {field}{}", response_diagnostics(.status, .log_id.as_deref()))]
    MissingResponseField {
        /// Expected path in the response.
        field: &'static str,
        /// HTTP status, if available.
        status: Option<u16>,
        /// Diagnostic ID, if available.
        log_id: Option<String>,
    },
    /// A response field was present but unusable.
    #[error("invalid response field {field} ({reason:?}){}", response_diagnostics(.status, .log_id.as_deref()))]
    InvalidResponseField {
        /// Path in the response.
        field: &'static str,
        /// Malformed value or explicit conflict.
        reason: ResponseFieldFailure,
        /// HTTP status, if available.
        status: Option<u16>,
        /// Diagnostic ID, if available.
        log_id: Option<String>,
    },
    /// A Spark app export did not return an archive.
    #[error("Spark app export returned a non-archive response (HTTP {status}, log ID {log_id:?})")]
    InvalidSparkArchive {
        /// HTTP response status.
        status: u16,
        /// Diagnostic ID, if available.
        log_id: Option<String>,
    },
    /// A local credential operation failed.
    #[error("token error: {0}")]
    Token(#[from] TokenError),
    /// An OAuth grant was rejected. Server text and credentials are omitted.
    #[error("OAuth grant rejected ({reason}, code {code:?}){}", response_diagnostics(.status, .log_id.as_deref()))]
    OAuthTokenRejected {
        /// Recognized reason or a redacted rejection.
        reason: OAuthRejection,
        /// Nonzero business code, when available.
        code: Option<i64>,
        /// Actual HTTP status, when available.
        status: Option<u16>,
        /// Diagnostic ID, if supplied.
        log_id: Option<String>,
    },
    /// A webhook, callback or WebSocket operation failed.
    #[error("event error: {0}")]
    Event(#[from] EventError),
    /// An Agent response could not be opened, decoded or delivered.
    #[error("Agent request failed ({reason}){}", response_diagnostics(.status, .log_id.as_deref()))]
    Agent {
        /// Failure classification independent of server text.
        reason: crate::service::agent::AgentFailure,
        /// HTTP status if a response was received.
        status: Option<u16>,
        /// Platform diagnostic ID if supplied.
        log_id: Option<String>,
    },

    /// A message attachment could not be delivered as one complete file.
    #[error("IM resource download failed ({reason}, HTTP {status}, log ID {log_id:?})")]
    MessageResourceDownload {
        /// Failure classification without the resource key, validator or response body.
        reason: crate::service::im::MessageResourceDownloadFailure,
        /// Status of the response that failed validation or delivery.
        status: u16,
        /// Platform diagnostic identifier, when available.
        log_id: Option<String>,
    },

    /// A signed Mail attachment could not be downloaded in full.
    #[error("Mail attachment download failed: {0}")]
    MailAttachmentDownload(#[from] crate::service::mail::MailAttachmentDownloadFailure),

    /// A Mail body field could not be decoded as Base64URL UTF-8 text.
    #[error("invalid Mail {field}: {reason}")]
    MailBodyDecode {
        /// Public field name, without its contents.
        field: &'static str,
        /// Encoding failure without the original bytes.
        reason: crate::service::mail::MailBodyDecodeFailure,
    },

    /// The supplied Minutes view statistics have an invalid response shape.
    #[error("invalid Minutes viewing statistics")]
    InvalidMinuteStatistics,

    /// The server indicated another page without a continuation token.
    #[error("missing pagination cursor")]
    MissingPageToken,

    /// The server returned a continuation token already seen in this traversal.
    #[error("repeated pagination cursor")]
    RepeatedPageToken,

    /// Registration was rejected, expired or returned an inconsistent response.
    #[error(
        "app registration failed ({reason:?}, HTTP {status:?}, code {code:?}, log ID {log_id:?})"
    )]
    RegistrationFailed {
        /// Classification independent of platform message text.
        reason: crate::registration::RegistrationFailure,
        /// HTTP status, absent when the local registration deadline expires.
        status: Option<u16>,
        /// Nonzero platform code, when supplied.
        code: Option<i64>,
        /// Platform diagnostic ID, when supplied.
        log_id: Option<String>,
    },
}

impl LarkError {
    /// Borrow the original failure through request and reconnect context.
    pub fn cause(&self) -> &Self {
        match self {
            #[cfg(feature = "messaging")]
            Self::UploadSourceRequest { source } => source.cause(),
            Self::Preflight { source }
            | Self::Refresh { source, .. }
            | Self::Unconfirmed { source, .. } => source.cause(),
            #[cfg(feature = "ws")]
            Self::Event(EventError::ReconnectExhausted { source, .. }) => source.cause(),
            other => other,
        }
    }

    /// Inspect a platform error envelope, when one exists.
    pub fn code_error(&self) -> Option<&CodeError> {
        match self.cause() {
            Self::Api(error) => Some(error),
            _ => None,
        }
    }

    /// Nonzero numeric platform code. HTTP and WebSocket status codes are separate.
    pub fn api_code(&self) -> Option<i64> {
        match self.cause() {
            Self::Api(error) => Some(error.code),
            Self::Transport(TransportError::Status { code, .. })
            | Self::RegistrationFailed { code, .. }
            | Self::OAuthTokenRejected { code, .. } => *code,
            _ => None,
        }
        .filter(|&code| code != 0)
    }

    /// Actual HTTP status, when the SDK received response headers.
    pub fn status(&self) -> Option<u16> {
        match self.cause() {
            Self::Api(error) => error.status,
            Self::Json(error)
            | Self::Transport(TransportError::InvalidResponse { source: error, .. }) => {
                error.status
            }
            Self::Transport(TransportError::Status { status, .. })
            | Self::InvalidSparkArchive { status, .. }
            | Self::MessageResourceDownload { status, .. }
            | Self::MailAttachmentDownload(MailAttachmentDownloadFailure::Status(status)) => {
                Some(*status)
            }
            Self::Transport(
                TransportError::Timeout { status, .. } | TransportError::Body { status, .. },
            )
            | Self::Agent { status, .. }
            | Self::DPoPGrant { status, .. }
            | Self::RegistrationFailed { status, .. }
            | Self::MissingResponseField { status, .. }
            | Self::InvalidResponseField { status, .. }
            | Self::OAuthTokenRejected { status, .. } => *status,
            #[cfg(feature = "ws")]
            Self::Event(EventError::Handshake { status, .. }) => Some(*status),
            _ => None,
        }
        .filter(|&status| status != 0)
    }

    /// Borrow a nonblank platform diagnostic ID, falling back to a request ID.
    pub fn log_id(&self) -> Option<&str> {
        match self.cause() {
            Self::Api(error) => error.log_id(),
            Self::Json(error)
            | Self::Transport(TransportError::InvalidResponse { source: error, .. }) => {
                error.log_id.as_deref()
            }
            Self::Transport(TransportError::Status {
                log_id, request_id, ..
            }) => log_id
                .as_deref()
                .filter(|id| !id.trim().is_empty())
                .or(request_id.as_deref()),
            Self::Transport(
                TransportError::Body { log_id, .. } | TransportError::Timeout { log_id, .. },
            )
            | Self::Agent { log_id, .. }
            | Self::DPoPGrant { log_id, .. }
            | Self::RegistrationFailed { log_id, .. }
            | Self::OAuthTokenRejected { log_id, .. }
            | Self::MessageResourceDownload { log_id, .. }
            | Self::MissingResponseField { log_id, .. }
            | Self::InvalidResponseField { log_id, .. }
            | Self::InvalidSparkArchive { log_id, .. } => log_id.as_deref(),
            #[cfg(feature = "ws")]
            Self::Event(EventError::Handshake { log_id, .. }) => log_id.as_deref(),
            _ => None,
        }
        .filter(|id| !id.trim().is_empty())
    }

    /// Inspect a JSON conversion failure across HTTP, card, event and DPoP boundaries.
    pub fn json_error(&self) -> Option<&JsonError> {
        match self.cause() {
            Self::Json(error)
            | Self::Transport(TransportError::InvalidResponse { source: error, .. })
            | Self::CardSerialization { source: error, .. }
            | Self::MessageContent(MessageContentError::Json { source: error, .. })
            | Self::Event(
                EventError::Body(error) | EventError::Payload(error) | EventError::Callback(error),
            )
            | Self::DPoPProof(DPoPError::Serialize(error)) => Some(error),
            _ => None,
        }
    }

    /// Inspect a local message decoding failure.
    pub fn message_content_error(&self) -> Option<&MessageContentError> {
        match self.cause() {
            Self::MessageContent(error) => Some(error),
            _ => None,
        }
    }

    /// Inspect a transport failure without depending on an HTTP library.
    pub fn transport(&self) -> Option<&TransportError> {
        match self.cause() {
            Self::Transport(error) => Some(error),
            _ => None,
        }
    }

    /// Inspect a webhook, callback or WebSocket failure.
    pub fn event(&self) -> Option<&EventError> {
        match self {
            Self::Event(error) => Some(error),
            _ => None,
        }
    }

    /// Inspect a token acquisition or storage failure.
    pub fn token_error(&self) -> Option<&TokenError> {
        match self.cause() {
            Self::Token(error) => Some(error),
            _ => None,
        }
    }

    /// Inspect a recognized OAuth grant failure.
    pub fn oauth_rejection(&self) -> Option<OAuthRejection> {
        match self.cause() {
            Self::OAuthTokenRejected { reason, .. } => Some(*reason),
            Self::Api(error) => error.oauth_rejection,
            _ => None,
        }
    }

    /// Inspect a registration failure.
    pub fn registration_failure(&self) -> Option<RegistrationFailure> {
        match self.cause() {
            Self::RegistrationFailed { reason, .. } => Some(*reason),
            _ => None,
        }
    }

    /// Inspect a DPoP failure.
    pub fn dpop(&self) -> Option<&DPoPError> {
        match self.cause() {
            Self::DPoPProof(error) | Self::DPoPGrant { reason: error, .. } => Some(error),
            _ => None,
        }
    }

    /// Whether a local deadline expired or the HTTP endpoint reported a timeout.
    pub fn is_timeout(&self) -> bool {
        if matches!(self.status(), Some(408 | 504)) {
            return true;
        }
        match self.cause() {
            Self::Transport(TransportError::Timeout { .. })
            | Self::Event(EventError::CardCallbackTimeout)
            | Self::MailAttachmentDownload(MailAttachmentDownloadFailure::Timeout)
            | Self::RegistrationFailed {
                reason: RegistrationFailure::Expired,
                status: None,
                ..
            }
            | Self::Agent {
                reason:
                    AgentFailure::OpenTimeout | AgentFailure::IdleTimeout | AgentFailure::TotalTimeout,
                ..
            } => true,
            Self::Io(error) => error.kind == std::io::ErrorKind::TimedOut,
            #[cfg(feature = "ws")]
            Self::Event(EventError::IdleTimeout(_) | EventError::WriteTimeout(_)) => true,
            #[cfg(feature = "ws")]
            Self::Event(EventError::WebSocket {
                io: Some(error), ..
            }) => error.kind == std::io::ErrorKind::TimedOut,
            _ => false,
        }
    }

    /// Whether the server reported HTTP 429.
    pub fn is_rate_limited(&self) -> bool {
        self.status() == Some(429)
    }

    /// Whether waiting or reconnecting might resolve this condition. This does
    /// not authorize replay. Check the operation's side effects and idempotency.
    pub fn is_retryable(&self) -> bool {
        if self.api_code().is_some() && !matches!(self.status(), Some(429 | 504)) {
            return false;
        }
        if matches!(self.status(), Some(408 | 429 | 500 | 502 | 503 | 504)) {
            return true;
        }
        match self.cause() {
            Self::Transport(TransportError::Timeout {
                phase: TimeoutPhase::Workflow,
                ..
            })
            | Self::Event(EventError::CardCallbackTimeout)
            | Self::RegistrationFailed { .. } => false,
            Self::Transport(TransportError::Connection {
                reason: ConnectionFailure::Io | ConnectionFailure::Send,
                io: Some(io),
            }) => matches!(
                io.kind,
                std::io::ErrorKind::ConnectionRefused
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
                    | std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::TimedOut
                    | std::io::ErrorKind::Interrupted
                    | std::io::ErrorKind::WouldBlock
                    | std::io::ErrorKind::HostUnreachable
                    | std::io::ErrorKind::NetworkUnreachable
            ),
            Self::Transport(
                TransportError::Connection {
                    reason:
                        ConnectionFailure::Dns
                        | ConnectionFailure::PoolLimit
                        | ConnectionFailure::Closed,
                    ..
                }
                | TransportError::Body {
                    reason: BodyFailure::Interrupted,
                    ..
                },
            )
            | Self::Agent {
                reason: AgentFailure::Read,
                ..
            }
            | Self::MailAttachmentDownload(MailAttachmentDownloadFailure::Incomplete)
            | Self::MessageResourceDownload {
                reason: MessageResourceDownloadFailure::Interrupted,
                ..
            } => true,
            _ => self.is_timeout(),
        }
    }

    /// What the SDK can establish about a resource write. A transport failure
    /// alone does not prove that a write had no effect.
    pub fn submission_state(&self) -> SubmissionState {
        match self {
            #[cfg(feature = "messaging")]
            Self::UploadReaderStopped { .. } | Self::UploadSourceRequest { .. } => {
                SubmissionState::NotSubmitted
            }
            Self::Preflight { .. }
            | Self::IllegalParam(_)
            | Self::CardSerialization { .. }
            | Self::MessageContent(_)
            | Self::DPoPProof(_)
            | Self::Token(_)
            | Self::Io(_)
            | Self::InvalidBase64(_)
            | Self::Json(JsonError {
                phase: JsonPhase::Encode,
                ..
            }) => SubmissionState::NotSubmitted,
            Self::Transport(error) if error.can_exclude_submission() => {
                SubmissionState::NotSubmitted
            }
            Self::MissingResponseField { .. }
            | Self::InvalidResponseField { .. }
            | Self::DPoPGrant { .. } => SubmissionState::InvalidReceipt,
            Self::Api(error) if error.pending_delivery => SubmissionState::Unconfirmed,
            Self::Api(_) | Self::Refresh { .. } | Self::OAuthTokenRejected { .. } => {
                SubmissionState::Rejected
            }
            Self::Transport(TransportError::Status {
                status: 400..=499, ..
            }) if self.status() != Some(408) => SubmissionState::Rejected,
            _ => SubmissionState::Unconfirmed,
        }
    }

    pub(crate) fn preflight(self) -> Self {
        if self.submission_state() == SubmissionState::NotSubmitted {
            self
        } else {
            Self::Preflight {
                source: Box::new(self),
            }
        }
    }

    /// Classify a failed Agent exchange without inspecting the response body.
    pub fn agent_failure(&self) -> Option<&crate::service::agent::AgentFailure> {
        match self.cause() {
            Self::Agent { reason, .. } => Some(reason),
            _ => None,
        }
    }

    /// Inspect a signed attachment failure without retaining the URL or body.
    pub fn mail_attachment_download_failure(
        &self,
    ) -> Option<&crate::service::mail::MailAttachmentDownloadFailure> {
        match self.cause() {
            Self::MailAttachmentDownload(reason) => Some(reason),
            _ => None,
        }
    }

    /// Inspect a Mail text decoding failure without exposing the encoded value.
    pub fn mail_body_decode_failure(&self) -> Option<&crate::service::mail::MailBodyDecodeFailure> {
        match self.cause() {
            Self::MailBodyDecode { reason, .. } => Some(reason),
            _ => None,
        }
    }

    /// Classify an IM attachment protocol or delivery failure.
    pub fn message_resource_download_failure(
        &self,
    ) -> Option<&crate::service::im::MessageResourceDownloadFailure> {
        match self.cause() {
            Self::MessageResourceDownload { reason, .. } => Some(reason),
            _ => None,
        }
    }
}

impl From<crate::resp::CodeError> for LarkError {
    fn from(e: crate::resp::CodeError) -> Self {
        Self::Api(Box::new(e))
    }
}
