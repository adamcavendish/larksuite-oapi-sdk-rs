/// Errors returned by SDK operations.
#[derive(Debug, thiserror::Error)]
pub enum LarkError {
    /// A DPoP token does not match its key binding or the selected request token.
    #[error("DPoP binding error: {0}")]
    DPoPBinding(String),

    /// Failed to produce a fresh DPoP proof for this request attempt.
    #[error("DPoP proof error: {0}")]
    DPoPProof(#[from] crate::dpop::DPoPError),
    /// A required parameter is missing or invalid (caught before sending the request).
    #[error("illegal parameter: {0}")]
    IllegalParam(String),

    /// A local parameter failed validation before the first request.
    #[error("invalid {field}: {requirement}")]
    InvalidParameter {
        /// Parameter name, without the supplied value.
        field: &'static str,
        /// Requirement imposed by this operation.
        requirement: &'static str,
    },

    /// An application-provided card value could not be serialized.
    #[error("failed to serialize card field {field}")]
    CardSerialization {
        /// Field name without the application data or the serializer's error text.
        field: &'static str,
    },

    /// The HTTP client's configured timeout was exceeded.
    #[error("client timeout: {0}")]
    ClientTimeout(String),

    /// The server returned HTTP 504 Gateway Timeout.
    #[error("server timeout: {0}")]
    ServerTimeout(String),

    /// The server returned HTTP 429 Too Many Requests.
    #[error("rate limited: {0}")]
    RateLimited(String),

    /// TCP connection to the server failed.
    #[error("dial failed: {0}")]
    DialFailed(String),

    /// The Lark API returned a non-zero business error code.
    #[error("api error: {0}")]
    Api(Box<crate::resp::CodeError>),

    /// An HTTP-level error from the underlying HTTP client.
    #[error("http error: {0}")]
    Http(#[from] aioduct::Error),

    /// JSON serialization or deserialization failed.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    /// Failed to obtain an access token (e.g. missing app ticket for marketplace apps).
    #[error("token error: {0}")]
    Token(String),

    /// An Agent response could not be opened, decoded or delivered.
    #[error("Agent request failed ({reason}, HTTP {status:?}, log ID {log_id:?})")]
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

    /// The request was retried the maximum number of times without success.
    #[error("max retries exceeded")]
    MaxRetries,

    /// An error in the event dispatch pipeline.
    #[error("event error: {0}")]
    Event(String),

    /// AES decryption or signature verification failed.
    #[error("crypto error: {0}")]
    Crypto(String),

    /// App registration flow error.
    #[error("registration error: {0}")]
    Registration(String),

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

    /// LarkClient assertion (JWT bearer) error.
    #[error("client assertion error: {0}")]
    ClientAssertion(String),

    /// The OAuth endpoint rejected a client-assertion token request.
    #[error("oauth token response error: code={code}, msg={message}")]
    OAuthTokenRejected {
        code: i64,
        message: String,
        challenge_url: Option<String>,
        hint: Option<String>,
    },
}

impl LarkError {
    /// Classify a failed Agent exchange without inspecting the response body.
    pub fn agent_failure(&self) -> Option<&crate::service::agent::AgentFailure> {
        match self {
            Self::Agent { reason, .. } => Some(reason),
            _ => None,
        }
    }

    /// Inspect a signed attachment failure without retaining the URL or body.
    pub fn mail_attachment_download_failure(
        &self,
    ) -> Option<&crate::service::mail::MailAttachmentDownloadFailure> {
        match self {
            Self::MailAttachmentDownload(reason) => Some(reason),
            _ => None,
        }
    }

    /// Inspect a Mail text decoding failure without exposing the encoded value.
    pub fn mail_body_decode_failure(&self) -> Option<&crate::service::mail::MailBodyDecodeFailure> {
        match self {
            Self::MailBodyDecode { reason, .. } => Some(reason),
            _ => None,
        }
    }

    /// Classify an IM attachment protocol or delivery failure.
    pub fn message_resource_download_failure(
        &self,
    ) -> Option<&crate::service::im::MessageResourceDownloadFailure> {
        match self {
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
