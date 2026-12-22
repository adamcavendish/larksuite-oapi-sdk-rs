//! Spark automation webhook credentials.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::super::sensitive_response::{decode_response, invalid_response, required_segment};
use super::write::{status, trigger_name};
use super::{AutomationResource, RESOURCE};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{RestRequest, validate_user_json};

/// The callback URL to rotate. The other environment keeps its URL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum AutomationWebhookEnvironment {
    /// Callback used for previews.
    Preview,
    /// Callback used by the running application.
    Runtime,
}

/// Bearer token issued when enabling or resetting webhook authentication.
#[derive(Serialize)]
pub struct IssuedWebhookToken {
    #[serde(skip)]
    token: String,
}

impl IssuedWebhookToken {
    /// Borrow the token for secure storage. Trigger reads cannot recover it.
    pub fn token(&self) -> &str {
        &self.token
    }
}

impl fmt::Debug for IssuedWebhookToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedWebhookToken").finish_non_exhaustive()
    }
}

/// Replacement callback URL. The URL is omitted from debug output and serialization.
#[derive(Serialize)]
#[non_exhaustive]
pub struct IssuedWebhookUrl {
    /// The environment whose URL was replaced.
    pub environment: AutomationWebhookEnvironment,
    #[serde(skip)]
    url: String,
}

impl IssuedWebhookUrl {
    /// Borrow the replacement URL for secure distribution to webhook senders.
    pub fn url(&self) -> &str {
        &self.url
    }
}

impl fmt::Debug for IssuedWebhookUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedWebhookUrl")
            .field("environment", &self.environment)
            .finish_non_exhaustive()
    }
}

fn credential(
    primary: Option<String>,
    fallback: Option<String>,
    response: &ApiResp,
) -> Result<String, LarkError> {
    primary
        .into_iter()
        .chain(fallback)
        .find(|value| !value.trim().is_empty())
        .ok_or_else(|| invalid_response(RESOURCE, response, "missing webhook credential"))
}

fn issued_token(response: &ApiResp) -> Result<IssuedWebhookToken, LarkError> {
    #[derive(Deserialize)]
    struct TokenData {
        token_value: Option<String>,
        token: Option<String>,
    }
    let data: TokenData = decode_response(RESOURCE, response)?
        .ok_or_else(|| invalid_response(RESOURCE, response, "missing webhook token data"))?;
    Ok(IssuedWebhookToken {
        token: credential(data.token_value, data.token, response)?,
    })
}

impl AutomationResource<'_> {
    /// Require bearer authentication for callbacks. Sends once with a user token
    /// and `spark:app:write`. Store the issued token securely.
    pub async fn enable_webhook_token(
        &self,
        app_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<IssuedWebhookToken, LarkError> {
        let response = self.set_webhook_token(app_id, name, true, option).await?;
        issued_token(&response)
    }

    /// Remove the bearer-token requirement without disabling the trigger.
    /// Sends once with a user token and `spark:app:write`. Callbacks can then arrive unauthenticated.
    pub async fn disable_webhook_token(
        &self,
        app_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        #[derive(Deserialize)]
        struct TokenStatus {
            token_enabled: Option<bool>,
        }

        let response = self.set_webhook_token(app_id, name, false, option).await?;
        if decode_response::<TokenStatus>(RESOURCE, &response)?
            .is_some_and(|s| s.token_enabled == Some(true))
        {
            return Err(invalid_response(
                RESOURCE,
                &response,
                "webhook token still enabled",
            ));
        }
        Ok(())
    }

    async fn set_webhook_token(
        &self,
        app_id: &str,
        name: &str,
        enabled: bool,
        option: &RequestOption,
    ) -> Result<ApiResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/spark/v1/apps/:app_id/triggers/:name/webhook/token/status",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .path_param("name", trigger_name(name)?)
        .json_body(&serde_json::json!({"status":status(enabled), "token_type":"bearerToken"}))?
        .without_replay()
        .send_raw()
        .await
    }

    /// Rotate a bearer token once with a user token and `spark:app:write`.
    /// The old credential stops working immediately.
    pub async fn reset_webhook_token(
        &self,
        app_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<IssuedWebhookToken, LarkError> {
        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/triggers/:name/webhook/token/reset",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .path_param("name", trigger_name(name)?)
        .json_body(&serde_json::json!({"token_type":"bearerToken"}))?
        .without_replay()
        .send_raw()
        .await?;
        issued_token(&response)
    }

    /// Rotate one callback URL once with a user token and `spark:app:write`.
    /// The old URL stops working immediately. The SDK never invokes the callback.
    pub async fn reset_webhook_url(
        &self,
        app_id: &str,
        name: &str,
        environment: AutomationWebhookEnvironment,
        option: &RequestOption,
    ) -> Result<IssuedWebhookUrl, LarkError> {
        #[derive(Deserialize)]
        struct UrlData {
            preview_url: Option<String>,
            runtime_url: Option<String>,
            url: Option<String>,
        }

        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/triggers/:name/webhook/url/reset",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .path_param("name", trigger_name(name)?)
        .json_body(&serde_json::json!({"app_env":environment}))?
        .without_replay()
        .send_raw()
        .await?;
        let data: UrlData = decode_response(RESOURCE, &response)?
            .ok_or_else(|| invalid_response(RESOURCE, &response, "missing webhook URL data"))?;
        let selected = match environment {
            AutomationWebhookEnvironment::Preview => data.preview_url,
            AutomationWebhookEnvironment::Runtime => data.runtime_url,
        };
        Ok(IssuedWebhookUrl {
            environment,
            url: credential(selected, data.url, &response)?,
        })
    }
}
