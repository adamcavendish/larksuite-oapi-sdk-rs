#[cfg(feature = "ws")]
use std::time::Duration;

#[cfg(feature = "ws")]
use super::IoError;
use super::JsonError;

/// Stage of a WebSocket connection failure.
#[cfg(feature = "ws")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WebSocketOperation {
    /// Opening the connection.
    Connect,
    /// Reading a message.
    Read,
    /// Writing a message.
    Write,
}

/// Cause of a WebSocket failure without endpoint, frame, or connector text.
#[cfg(feature = "ws")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WebSocketFailure {
    /// The underlying socket failed.
    Io,
    /// A TLS operation failed.
    Tls,
    /// The peer sent invalid protocol data.
    Protocol,
    /// The channel was closed.
    Closed,
    /// A frame or write would exceed available capacity.
    Capacity,
    /// Opening the WebSocket failed.
    Handshake,
    /// An invalid URL was supplied.
    Url,
}

/// Webhook authentication, event decoding and live delivery failures.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum EventError {
    /// The credentials provider failed or unwound.
    #[error("webhook credentials provider failed")]
    Credentials,
    /// The request did not supply its signature.
    #[error("missing X-Lark-Signature header")]
    MissingSignature,
    /// The v2 event signature did not verify.
    #[error("signature verification failed")]
    Signature,
    /// The legacy card action signature did not verify.
    #[error("card signature verification failed")]
    CardSignature,
    /// The verification token did not match.
    #[error("verification token mismatch")]
    VerificationToken,
    /// The input was not valid UTF-8.
    #[error("invalid utf8 body")]
    Utf8,
    /// The encrypted envelope was too short for its initialization vector.
    #[error("encrypted data too short")]
    TruncatedCiphertext,
    /// Cipher initialization failed.
    #[error("cipher init failed")]
    Cipher,
    /// Decryption or padding validation failed.
    #[error("decryption failed")]
    Decryption,
    /// The webhook body was malformed.
    #[error("failed to parse body: {0}")]
    Body(#[source] JsonError),
    /// The typed event payload was malformed.
    #[error("failed to deserialize event payload: {0}")]
    Payload(#[source] JsonError),
    /// The callback payload was malformed.
    #[error("failed to deserialize callback payload: {0}")]
    Callback(#[source] JsonError),
    /// An action field is absent, null or incompatible with its requested type.
    #[error("invalid callback field {field} ({reason:?})")]
    CallbackField {
        /// Fixed protocol field name. User-defined form names are omitted.
        field: &'static str,
        /// Reason independent of user input or serializer text.
        reason: crate::event::CallbackFieldIssue,
    },
    /// A card handler missed the platform's three-second response window.
    #[error("card callback deadline elapsed")]
    CardCallbackTimeout,
    /// A caller-supplied handler could not process the event.
    #[error("event handler failed")]
    Handler,
    /// The message has no usable tenant in the authenticated app envelope.
    #[cfg(feature = "channel")]
    #[error("missing or invalid channel tenant")]
    ChannelTenant,
    /// The supplied app does not match the channel's configured app.
    #[cfg(feature = "channel")]
    #[error("channel app mismatch")]
    ChannelApp,
    /// The channel could not establish the bot's identity for this delivery.
    #[cfg(feature = "channel")]
    #[error("channel bot identity unavailable")]
    BotIdentityUnavailable,
    /// Every slot is pinned or has a refresh in progress.
    #[cfg(feature = "channel")]
    #[error("channel bot identity cache has no available slot")]
    BotIdentityCapacity,
    /// A duplicate delivery arrived during an in-progress handler.
    #[cfg(feature = "channel")]
    #[error("message is still being handled")]
    DeliveryPending,
    /// Endpoint discovery produced an invalid gateway URL.
    #[cfg(feature = "ws")]
    #[error("invalid WebSocket endpoint URL")]
    Endpoint,
    /// The gateway rejected a WebSocket upgrade.
    #[cfg(feature = "ws")]
    #[error(
        "WebSocket upgrade rejected (HTTP {status}, gateway code {code:?}, auth code {auth_code:?}, log ID {log_id:?})"
    )]
    Handshake {
        /// Actual HTTP upgrade status.
        status: u16,
        /// Numeric status from the gateway header, if present.
        code: Option<i64>,
        /// Numeric authentication code, if supplied.
        auth_code: Option<i64>,
        /// Diagnostic ID when supplied.
        log_id: Option<String>,
    },
    /// A WebSocket transport operation failed.
    #[cfg(feature = "ws")]
    #[error("WebSocket {operation:?} failed ({reason:?}, I/O {io:?})")]
    WebSocket {
        /// Operation that failed.
        operation: WebSocketOperation,
        /// Transport reason.
        reason: WebSocketFailure,
        /// Extracted socket diagnostics if available.
        io: Option<IoError>,
    },
    /// A binary frame was not valid protobuf.
    #[cfg(feature = "ws")]
    #[error("WebSocket protobuf frame decode failed")]
    Frame,
    /// An established session received no data before its idle deadline.
    #[cfg(feature = "ws")]
    #[error("ws receive idle timeout after {0:?}")]
    IdleTimeout(Duration),
    /// Sending a WebSocket message exhausted its time budget.
    #[cfg(feature = "ws")]
    #[error("ws write timed out after {0:?}")]
    WriteTimeout(Duration),
    /// The ping task completed while the session was active.
    #[cfg(feature = "ws")]
    #[error("ws ping loop stopped unexpectedly")]
    PingStopped,
    /// The ping task was cancelled.
    #[cfg(feature = "ws")]
    #[error("ws ping task cancelled")]
    PingCancelled,
    /// The ping task unwound.
    #[cfg(feature = "ws")]
    #[error("ws ping task panicked")]
    PingPanicked,
    /// The last reconnect attempt failed.
    #[cfg(feature = "ws")]
    #[error("ws reconnect attempts exhausted after {retries} retries: {source}")]
    ReconnectExhausted {
        /// Reconnect budget from the gateway.
        retries: i64,
        /// Cause of the final failure.
        source: Box<super::LarkError>,
    },
}
