//! Response diagnostics for endpoints whose payloads may contain sensitive data.

use crate::config::Config;
use crate::error::LarkError;
use crate::req::ApiReq;
use crate::resp::{ApiResp, CodeError, CodeErrorInfo};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SensitiveResource {
    ApprovalInitiation,
    Collaborator,
    AutomationTrigger,
    OpenApiKey,
    SqlCommands,
    DdlChanges,
    #[cfg(feature = "ws")]
    WsTenantToken,
}

impl SensitiveResource {
    /// Raw and compatibility calls can reach the same routes as typed resources.
    pub(super) fn for_request(config: &Config, req: &ApiReq) -> Option<Self> {
        // Keep the logical resource identity even when a resolver replaces the entire path.
        Self::from_path(&req.api_path).or_else(|| {
            if config.base_url.contains("/open-apis/") || !req.path_params.0.is_empty() {
                Self::from_path(&super::build_url(config, req))
            } else {
                None
            }
        })
    }

    pub(super) fn from_path(path: &str) -> Option<Self> {
        let path = path.split(['?', '#']).next()?;
        // The submitted form is JSON inside a string, opaque to key-based redaction.
        if path
            .trim_end_matches('/')
            .ends_with("/open-apis/approval/v4/instances/initiate")
        {
            return Some(Self::ApprovalInitiation);
        }
        let (_, app) = path.rsplit_once("/open-apis/spark/v1/apps/")?;
        let (_, route) = app.split_once('/')?;
        match route.split('/').next()? {
            "members" | "member-settings" => Some(Self::Collaborator),
            "triggers" => Some(Self::AutomationTrigger),
            "oapi_apikeys" => Some(Self::OpenApiKey),
            "db" if route == "db/changelog_list" => Some(Self::DdlChanges),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::ApprovalInitiation => "Approval initiation",
            Self::Collaborator => "Spark collaborator",
            Self::AutomationTrigger => "Spark automation trigger",
            Self::OpenApiKey => "Spark OpenAPI key",
            Self::SqlCommands => "Spark SQL",
            Self::DdlChanges => "Spark DDL history",
            #[cfg(feature = "ws")]
            Self::WsTenantToken => "WebSocket tenant token bootstrap",
        }
    }

    pub(super) fn gateway_diagnostics(self, method: &http::Method) -> bool {
        self == Self::Collaborator || method == http::Method::GET
    }

    pub(super) fn decode_redirect(self) -> bool {
        self == Self::Collaborator
    }

    pub(crate) fn body_error(self, response: &ApiResp) -> LarkError {
        response.invalid_sensitive_response(self.name(), "failed to read response body")
    }

    // Only carry a numeric platform code and a diagnostic ID across this boundary.
    pub(crate) fn rejection(
        self,
        response: &ApiResp,
        code: i64,
        body_id: Option<&str>,
    ) -> CodeError {
        let body_id = body_id.filter(|id| !id.trim().is_empty());
        // OpenAPI key token errors historically prefer the platform's log ID.
        let id = if self == Self::OpenApiKey && super::is_token_invalid_error(code) {
            body_id.or_else(|| response.diagnostic_id())
        } else {
            response.diagnostic_id().or(body_id)
        };
        let msg = match self {
            Self::OpenApiKey => format!("{} request rejected", self.name()),
            _ => format!(
                "{} request rejected (HTTP {})",
                self.name(),
                response.status_code
            ),
        };
        CodeError {
            code,
            msg,
            error: id.map(|id| CodeErrorInfo {
                log_id: Some(id.to_owned()),
                ..Default::default()
            }),
        }
    }

    pub(crate) fn redact_error(self, response: &ApiResp, error: LarkError) -> LarkError {
        match error {
            LarkError::Api(error) => self
                .rejection(
                    response,
                    error.code,
                    error.error.as_ref().and_then(|info| info.log_id.as_deref()),
                )
                .into(),
            LarkError::Json(_) => {
                response.invalid_sensitive_response(self.name(), "invalid response data")
            }
            LarkError::Http(_) => {
                response.invalid_sensitive_response(self.name(), "unexpected HTTP status")
            }
            other => other,
        }
    }
}
