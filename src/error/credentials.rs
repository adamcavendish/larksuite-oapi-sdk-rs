use super::TransportError;

/// Local credential acquisition and storage failures. Provider text is omitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TokenError {
    /// A marketplace app requires an app ticket.
    #[error("app ticket is required for marketplace apps")]
    MissingAppTicket,
    /// The token cache could not be read.
    #[error("token cache read failed")]
    CacheRead,
    /// The token cache could not be updated.
    #[error("token cache write failed")]
    CacheWrite,
    /// A token provider was unavailable.
    #[error("access token provider failed")]
    Provider,
    /// The provider supplied an unusable WebSocket tenant token.
    #[cfg(feature = "ws")]
    #[error("invalid WebSocket tenant access token")]
    InvalidTenantToken,
    /// A user requested an app access token in client assertion mode.
    #[error("AppAccessToken is not available in ClientAssertion mode")]
    AppTokenUnsupported,
    /// No client assertion provider is configured.
    #[error("client assertion provider is not configured")]
    MissingAssertionProvider,
    /// Acquiring an assertion failed.
    #[error("client assertion provider failed")]
    AssertionProvider,
    /// A provider returned a blank assertion.
    #[error("client assertion token is empty")]
    EmptyAssertion,
}

/// OAuth rejection name from a fixed vocabulary. Descriptions, URLs, hints and
/// unrecognized names are omitted because they may echo credentials.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum OAuthRejection {
    /// The server rejected the DPoP proof.
    #[error("invalid_dpop_proof")]
    InvalidDPoPProof,
    /// The grant is invalid or expired.
    #[error("invalid_grant")]
    InvalidGrant,
    /// Client authentication failed.
    #[error("invalid_client")]
    InvalidClient,
    /// The OAuth request is invalid.
    #[error("invalid_request")]
    InvalidRequest,
    /// The client cannot use this grant.
    #[error("unauthorized_client")]
    UnauthorizedClient,
    /// The grant type is unsupported.
    #[error("unsupported_grant_type")]
    UnsupportedGrantType,
    /// The requested scope is invalid.
    #[error("invalid_scope")]
    InvalidScope,
    /// Device authorization has not completed.
    #[error("authorization_pending")]
    AuthorizationPending,
    /// The server requested a longer polling interval.
    #[error("slow_down")]
    SlowDown,
    /// The user denied authorization.
    #[error("access_denied")]
    AccessDenied,
    /// The device code expired.
    #[error("expired_token")]
    ExpiredToken,
    /// The server returned no recognized OAuth error name.
    #[error("OAuth rejection")]
    Unspecified,
}

impl OAuthRejection {
    pub(crate) fn from_name(name: &str) -> Self {
        match name {
            "invalid_dpop_proof" => Self::InvalidDPoPProof,
            "invalid_grant" => Self::InvalidGrant,
            "invalid_client" => Self::InvalidClient,
            "invalid_request" => Self::InvalidRequest,
            "unauthorized_client" => Self::UnauthorizedClient,
            "unsupported_grant_type" => Self::UnsupportedGrantType,
            "invalid_scope" => Self::InvalidScope,
            "authorization_pending" => Self::AuthorizationPending,
            "slow_down" => Self::SlowDown,
            "access_denied" => Self::AccessDenied,
            "expired_token" => Self::ExpiredToken,
            _ => Self::Unspecified,
        }
    }
}

impl super::LarkError {
    /// Keep only classified signals across a caller-supplied credential boundary.
    pub(crate) fn redact_provider(self, fallback: TokenError) -> Self {
        fn safe_id(id: &str) -> bool {
            !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_graphic())
        }
        match self {
            Self::Api(error) => {
                let mut safe = crate::CodeError::new(error.code, fallback.to_string());
                if let Some(id) = error.log_id().filter(|id| safe_id(id)) {
                    safe = safe.with_log_id(id);
                }
                safe.status = error.status;
                safe.oauth_rejection = error.oauth_rejection;
                safe.into()
            }
            Self::OAuthTokenRejected {
                code,
                reason,
                status,
                log_id,
            } => Self::OAuthTokenRejected {
                code,
                reason,
                status,
                log_id: log_id.filter(|id| safe_id(id)),
            },
            Self::Transport(mut error) => {
                match &mut error {
                    TransportError::Status {
                        log_id, request_id, ..
                    } => {
                        *log_id = log_id.take().filter(|id| safe_id(id));
                        *request_id = request_id.take().filter(|id| safe_id(id));
                    }
                    TransportError::Body { log_id, .. }
                    | TransportError::Timeout { log_id, .. } => {
                        *log_id = log_id.take().filter(|id| safe_id(id));
                    }
                    TransportError::InvalidResponse { .. } => return fallback.into(),
                    _ => {}
                }
                error.into()
            }
            _ => fallback.into(),
        }
    }
}
