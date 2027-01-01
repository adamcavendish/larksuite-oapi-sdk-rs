use super::V1;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_tenant_json};

/// Request body for update password.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct UpdatePasswordReqBody {
    /// User ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// At least eight characters from two or more of letters, numbers and symbols.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Require reset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_reset: Option<bool>,
}
redacted_debug!(UpdatePasswordReqBody);

/// Operations for password.
pub struct PasswordResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V1<'a> {
    /// Access password operations.
    pub fn password(&self) -> PasswordResource<'a> {
        PasswordResource {
            config: self.session.config,
        }
    }
}

fn valid_password(value: &str) -> bool {
    let letters = value.chars().any(char::is_alphabetic);
    let numbers = value.chars().any(char::is_numeric);
    let symbols = value
        .chars()
        .any(|ch| !ch.is_alphanumeric() && !ch.is_whitespace() && !ch.is_control());
    value.chars().count() >= 8
        && [letters, numbers, symbols]
            .into_iter()
            .filter(|present| *present)
            .count()
            >= 2
}

impl PasswordResource<'_> {
    /// PUT `/open-apis/passport/v1/password`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn update(
        &self,
        user_id_type: Option<&str>,
        body: &UpdatePasswordReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        if body
            .user_id
            .as_deref()
            .is_none_or(|id| id.trim().is_empty())
            || !body.password.as_deref().is_some_and(valid_password)
        {
            return Err(LarkError::invalid(
                "password",
                "provide a user ID and a password with at least eight characters and two character classes",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/passport/v1/password",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }
}
