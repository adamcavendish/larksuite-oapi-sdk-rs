use std::io::ErrorKind;

use http::HeaderMap;

use super::{IoError, JsonError, LarkError};
use crate::resp::{ApiResp, diagnostic_header_id};

/// Which deadline expired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TimeoutPhase {
    /// Establishing a connection.
    Connect,
    /// Writing the request.
    Write,
    /// Reading the response, including a stalled buffered body.
    Read,
    /// The entire HTTP attempt.
    Total,
    /// An operation spanning multiple attempts, such as device authorization.
    Workflow,
}

/// Classification of a failed HTTP exchange before a response body was available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConnectionFailure {
    /// Name resolution failed.
    Dns,
    /// The TLS handshake or protocol failed.
    Tls,
    /// The socket operation itself failed.
    Io,
    /// A connection closed before a response arrived.
    Closed,
    /// An HTTP protocol failure.
    Protocol,
    /// The local connection pool had no capacity.
    PoolLimit,
    /// Sending failed. Nested socket details may be available, but the
    /// transport did not identify a direct socket operation.
    Send,
}

/// Classification of a failed response body read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum BodyFailure {
    /// A peer interrupted the stream or a socket failed.
    Interrupted,
    /// The transport rejected malformed framing.
    Protocol,
    /// A consumer or the transport cancelled the stream.
    Cancelled,
    /// A configured response size limit was exceeded.
    TooLarge,
}

/// An HTTP exchange failed. No URL, headers, payload bytes, or foreign errors are retained.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TransportError {
    /// A response used an unexpected HTTP status.
    #[error(
        "HTTP {status} (log ID: {log_id:?}, request ID: {request_id:?}, platform code: {code:?})"
    )]
    Status {
        /// Actual HTTP status.
        status: u16,
        /// Nonzero platform code from a bounded gateway response, if present.
        code: Option<i64>,
        /// Platform diagnostic ID, when supplied.
        log_id: Option<String>,
        /// Request ID, when supplied independently of the platform log ID.
        request_id: Option<String>,
    },
    /// A request, body read, or workflow exceeded its deadline.
    #[error("{phase:?} timeout{}", super::response_diagnostics(.status, .log_id.as_deref()))]
    Timeout {
        /// Deadline that elapsed.
        phase: TimeoutPhase,
        /// Socket timeout diagnostics, when the operating system reported them.
        io: Option<IoError>,
        /// HTTP status when the headers arrived before the timeout.
        status: Option<u16>,
        /// Diagnostic ID when the headers arrived before the timeout.
        log_id: Option<String>,
    },
    /// Connecting or sending failed before a complete set of headers arrived.
    #[error("HTTP connection failed ({reason:?}, I/O {io:?})")]
    Connection {
        /// Failure category.
        reason: ConnectionFailure,
        /// Socket failure, when available.
        io: Option<IoError>,
    },
    /// The transport could not deliver the response body.
    #[error("failed to read response body ({reason:?}, I/O {io:?}){}", super::response_diagnostics(.status, .log_id.as_deref()))]
    Body {
        /// Failure category.
        reason: BodyFailure,
        /// Socket failure, when available.
        io: Option<IoError>,
        /// HTTP status if headers arrived.
        status: Option<u16>,
        /// Diagnostic ID when supplied.
        log_id: Option<String>,
    },
    /// The server returned an invalid redirect or exceeded the redirect limit.
    #[error("redirect failed (limit: {limit:?})")]
    Redirect {
        /// Configured maximum when the redirect limit was reached.
        limit: Option<usize>,
    },
    /// A sensitive response did not match the expected JSON schema.
    #[error("{resource} response: invalid response data ({source})")]
    InvalidResponse {
        /// SDK operation label, with no dynamic parameters.
        resource: &'static str,
        /// Decoder classification without input text or positions.
        source: JsonError,
    },
}

impl TransportError {
    pub(crate) fn status(status: u16, headers: &HeaderMap) -> Self {
        let id = |name: &str| {
            headers
                .get(name)?
                .to_str()
                .ok()
                .filter(|id| !id.trim().is_empty())
                .map(str::to_owned)
        };
        Self::Status {
            status,
            code: None,
            log_id: id(crate::constants::HTTP_HEADER_KEY_LOG_ID),
            request_id: id(crate::constants::HTTP_HEADER_KEY_REQUEST_ID)
                .or_else(|| id(crate::constants::HTTP_HEADER_REQUEST_ID)),
        }
    }

    pub(crate) fn timeout(phase: TimeoutPhase) -> Self {
        Self::Timeout {
            phase,
            io: None,
            status: None,
            log_id: None,
        }
    }

    pub(crate) fn body_timeout(status: u16, headers: &HeaderMap) -> Self {
        Self::Timeout {
            phase: TimeoutPhase::Read,
            io: None,
            status: Some(status),
            log_id: diagnostic_header_id(headers).map(str::to_owned),
        }
    }

    pub(crate) fn body(error: aioduct::Error, status: u16, log_id: Option<&str>) -> Self {
        let error = transport_source(&error);
        let (io, phase) = signals(error, TimeoutPhase::Read);
        if let Some(phase) = phase {
            return Self::Timeout {
                phase,
                io,
                status: Some(status),
                log_id: log_id.map(str::to_owned),
            };
        }
        let reason = match error {
            aioduct::Error::Hyper(e) if e.is_parse() || e.is_user() => BodyFailure::Protocol,
            aioduct::Error::Hyper(e) if e.is_canceled() => BodyFailure::Cancelled,
            _ => BodyFailure::Interrupted,
        };
        Self::Body {
            reason,
            io,
            status: Some(status),
            log_id: log_id.map(str::to_owned),
        }
    }

    pub(super) fn can_exclude_submission(&self) -> bool {
        match self {
            Self::Timeout {
                phase: TimeoutPhase::Connect,
                ..
            } => true,
            Self::Connection { reason, io } => {
                matches!(
                    reason,
                    ConnectionFailure::Dns | ConnectionFailure::PoolLimit
                ) || io.is_some_and(|io| {
                    matches!(
                        io.kind,
                        ErrorKind::ConnectionRefused
                            | ErrorKind::AddrNotAvailable
                            | ErrorKind::HostUnreachable
                            | ErrorKind::NetworkUnreachable
                    )
                })
            }
            _ => false,
        }
    }
}

// A remote-address wrapper hides the typed transport reason. Unwrap only at
// this dependency boundary. Never retain the address, error text, or source.
fn transport_source(mut error: &aioduct::Error) -> &aioduct::Error {
    while let aioduct::Error::RemoteAddr { source, .. } = error
        && let Some(inner) = source.downcast_ref::<aioduct::Error>()
    {
        error = inner;
    }
    error
}

fn signals(
    error: &aioduct::Error,
    fallback: TimeoutPhase,
) -> (Option<IoError>, Option<TimeoutPhase>) {
    let mut source = std::error::Error::source(error);
    let mut io = None;
    while let Some(cause) = source {
        if let Some(inner) = cause.downcast_ref::<std::io::Error>() {
            io = Some(IoError::extract(inner));
            break;
        }
        source = cause.source();
    }
    let phase = match error {
        aioduct::Error::ConnectTimeout => Some(TimeoutPhase::Connect),
        aioduct::Error::WriteTimeout => Some(TimeoutPhase::Write),
        aioduct::Error::ReadTimeout => Some(TimeoutPhase::Read),
        aioduct::Error::Hyper(e) if e.is_timeout() => Some(fallback),
        _ if error.is_timeout() || io.is_some_and(|io| io.kind == ErrorKind::TimedOut) => {
            Some(fallback)
        }
        _ => None,
    };
    (io, phase)
}

impl From<aioduct::Error> for LarkError {
    fn from(error: aioduct::Error) -> Self {
        extract(&error)
    }
}

fn extract(error: &aioduct::Error) -> LarkError {
    // Only a direct socket failure was eligible for the original retry
    // policy. Preserve nested I/O diagnostics without widening that policy.
    let direct_io = matches!(error, aioduct::Error::Io(_));
    let error = transport_source(error);
    let (io, phase) = signals(error, TimeoutPhase::Total);
    if let Some(phase) = phase {
        return TransportError::Timeout {
            phase,
            io,
            status: None,
            log_id: None,
        }
        .into();
    }
    let reason = match error {
        aioduct::Error::Status(status) => {
            return TransportError::status(status.as_u16(), &HeaderMap::new()).into();
        }
        aioduct::Error::InvalidHeader(_) => return LarkError::invalid_parameter("header"),
        aioduct::Error::HttpsOnly(_) => return LarkError::unsupported("url", "HTTPS is required"),
        aioduct::Error::Http(_) => return LarkError::invalid_parameter("request"),
        aioduct::Error::Unsupported(_) => {
            return LarkError::unsupported("request", "unsupported HTTP operation");
        }
        aioduct::Error::MessageSignature(_) => return LarkError::invalid_parameter("signature"),
        aioduct::Error::Redirect(_) => return TransportError::Redirect { limit: None }.into(),
        aioduct::Error::TooManyRedirects(limit) => {
            return TransportError::Redirect {
                limit: Some(*limit),
            }
            .into();
        }
        _ if error.is_dns() => ConnectionFailure::Dns,
        aioduct::Error::InvalidUrl(_) => return LarkError::invalid_parameter("url"),
        aioduct::Error::Tls(_) => ConnectionFailure::Tls,
        _ if error.is_pool_limit() => ConnectionFailure::PoolLimit,
        _ if direct_io => ConnectionFailure::Io,
        _ if error.is_closed() => ConnectionFailure::Closed,
        _ if io.is_some() => ConnectionFailure::Send,
        aioduct::Error::Hyper(_) => ConnectionFailure::Protocol,
        _ => ConnectionFailure::Send,
    };
    TransportError::Connection { reason, io }.into()
}

impl From<aioduct::SendError> for LarkError {
    fn from(error: aioduct::SendError) -> Self {
        error.into_error().into()
    }
}

impl ApiResp {
    pub(crate) fn status_error(&self) -> LarkError {
        TransportError::status(self.status_code, &self.header).into()
    }

    pub(crate) fn body_too_large(&self) -> LarkError {
        TransportError::Body {
            reason: BodyFailure::TooLarge,
            status: Some(self.status_code),
            log_id: self.diagnostic_id().map(str::to_owned),
            io: None,
        }
        .into()
    }

    pub(crate) fn body_error(&self, error: aioduct::Error) -> LarkError {
        TransportError::body(error, self.status_code, self.diagnostic_id()).into()
    }
}

#[cfg(test)]
mod tests {
    use super::{ConnectionFailure, ErrorKind, IoError, LarkError, TimeoutPhase, TransportError};

    fn wrapped(error: aioduct::Error) -> aioduct::Error {
        aioduct::Error::RemoteAddr {
            remote_addr: "192.0.2.1:443".parse().unwrap(),
            source: Box::new(error),
        }
    }

    #[test]
    fn wrapped_deadlines_preserve_their_phase_without_the_peer_address() {
        for (source, phase) in [
            (aioduct::Error::ConnectTimeout, TimeoutPhase::Connect),
            (aioduct::Error::ReadTimeout, TimeoutPhase::Read),
            (aioduct::Error::WriteTimeout, TimeoutPhase::Write),
            (aioduct::Error::Timeout, TimeoutPhase::Total),
        ] {
            let error = LarkError::from(wrapped(source));
            assert_eq!(error, TransportError::timeout(phase).into());
            assert!(error.is_timeout());
            assert!(!format!("{error:?} {error}").contains("192.0.2.1"));
        }
    }

    #[test]
    fn body_io_keeps_the_phase_and_response_diagnostics() {
        let source = wrapped(aioduct::Error::Io(std::io::Error::new(
            ErrorKind::TimedOut,
            "private-address",
        )));
        let error = TransportError::body(source, 200, Some("id"));
        assert_eq!(
            error,
            TransportError::Timeout {
                phase: TimeoutPhase::Read,
                io: Some(IoError {
                    kind: ErrorKind::TimedOut,
                    os_code: None
                }),
                status: Some(200),
                log_id: Some("id".into()),
            }
        );
        let source = std::io::Error::from_raw_os_error(2);
        let expected = IoError::extract(&source);
        let error = LarkError::from(wrapped(aioduct::Error::Io(source)));
        assert!(
            matches!(error.transport(), Some(TransportError::Connection {
            reason: ConnectionFailure::Send, io: Some(io),
        }) if io == &expected && io.os_code == Some(2))
        );
    }
}
