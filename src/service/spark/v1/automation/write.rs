//! Configure Spark automations separately from switching them on and off.

use serde::{Deserialize, Serialize};

use super::super::sensitive_response::{decode_response, invalid_response, required_segment};
use super::{AutomationCondition, AutomationResource, AutomationTriggerCondition, RESOURCE};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{RestRequest, validate_user_json};

/// A new automation. Spark creates it disabled unless explicitly enabled.
#[must_use]
pub struct CreateAutomationTriggerRequest<'a> {
    app_id: &'a str,
    name: &'a str,
    condition: AutomationCondition<'a>,
    description: Option<&'a str>,
    enabled: Option<bool>,
}

impl<'a> CreateAutomationTriggerRequest<'a> {
    /// Bind a condition to a trigger name of up to 100 characters.
    pub fn new(app_id: &'a str, name: &'a str, condition: AutomationCondition<'a>) -> Self {
        Self {
            app_id,
            name,
            condition,
            description: None,
            enabled: None,
        }
    }

    /// Set a nonblank description of up to 50 characters.
    pub fn description(mut self, description: &'a str) -> Self {
        self.description = Some(description);
        self
    }

    /// Set the initial status in the creation request. Enabling can start execution immediately.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = Some(enabled);
        self
    }
}

/// Change the description or condition of an existing trigger without changing its type or status.
#[must_use]
pub struct UpdateAutomationTriggerRequest<'a> {
    app_id: &'a str,
    name: &'a str,
    condition: Option<AutomationCondition<'a>>,
    description: Option<&'a str>,
}

impl<'a> UpdateAutomationTriggerRequest<'a> {
    /// Select a trigger. Supply at least one change before submitting.
    pub fn new(app_id: &'a str, name: &'a str) -> Self {
        Self {
            app_id,
            name,
            condition: None,
            description: None,
        }
    }

    /// Replace the condition with one of the same trigger type.
    pub fn condition(mut self, condition: AutomationCondition<'a>) -> Self {
        self.condition = Some(condition);
        self
    }

    /// Set a nonblank description of up to 50 characters.
    pub fn description(mut self, description: &'a str) -> Self {
        self.description = Some(description);
        self
    }
}

#[derive(Serialize)]
struct TriggerBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    trigger_type: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<&'a str>,
    #[serde(flatten)]
    condition: Option<&'a AutomationCondition<'a>>,
}

/// Trigger data reported after a write. Some responses only acknowledge the name.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[non_exhaustive]
pub struct AutomationTriggerWriteResult {
    /// Name of the affected trigger.
    pub name: String,
    /// Trigger type when reported.
    pub trigger_type: Option<String>,
    /// Current description when reported.
    pub description: Option<String>,
    /// Server-reported status.
    pub status: Option<String>,
    /// Returned condition. Webhook bearer tokens are discarded.
    pub trigger_condition: Option<AutomationTriggerCondition>,
}

fn write_result(response: &ApiResp) -> Result<AutomationTriggerWriteResult, LarkError> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Reply {
        Wrapped {
            trigger: AutomationTriggerWriteResult,
        },
        Direct(AutomationTriggerWriteResult),
    }
    match decode_response(RESOURCE, response)? {
        Some(Reply::Wrapped { trigger }) | Some(Reply::Direct(trigger))
            if !trigger.name.trim().is_empty() =>
        {
            Ok(trigger)
        }
        _ => Err(invalid_response(
            RESOURCE,
            response,
            "missing trigger acknowledgement",
        )),
    }
}

pub(super) fn trigger_name(name: &str) -> Result<&str, LarkError> {
    let name = required_segment("name", name)?;
    if name.chars().count() > 100 {
        return Err(LarkError::IllegalParam(
            "trigger names may contain at most 100 characters".into(),
        ));
    }
    Ok(name)
}

fn description(value: Option<&str>) -> Result<Option<&str>, LarkError> {
    let value = value.map(str::trim);
    if value.is_some_and(|s| s.is_empty() || s.chars().count() > 50) {
        return Err(LarkError::IllegalParam(
            "trigger descriptions must contain 1 to 50 characters".into(),
        ));
    }
    Ok(value)
}

pub(super) fn status(enabled: bool) -> &'static str {
    if enabled { "enabled" } else { "disabled" }
}

impl AutomationResource<'_> {
    /// Create a trigger with a user token and `spark:app:write`.
    /// Sends once without redirects or retries. Does not publish a handler.
    pub async fn create(
        &self,
        request: &CreateAutomationTriggerRequest<'_>,
        option: &RequestOption,
    ) -> Result<AutomationTriggerWriteResult, LarkError> {
        validate_user_json(self.config, option)?;
        let body = TriggerBody {
            name: Some(trigger_name(request.name)?),
            trigger_type: Some(request.condition.trigger_type().as_str()),
            status: request.enabled.map(status),
            description: description(request.description)?,
            condition: Some(&request.condition),
        };
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/triggers",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", request.app_id)?)
        .json_body(&body)?
        .without_replay()
        .send_raw()
        .await?;
        write_result(&response)
    }

    /// Send only the supplied configuration fields in one PUT with a user token
    /// and `spark:app:write`. Spark checks the existing trigger's type.
    pub async fn update(
        &self,
        request: &UpdateAutomationTriggerRequest<'_>,
        option: &RequestOption,
    ) -> Result<AutomationTriggerWriteResult, LarkError> {
        validate_user_json(self.config, option)?;
        if request.description.is_none() && request.condition.is_none() {
            return Err(LarkError::IllegalParam(
                "a trigger update requires a description or condition".into(),
            ));
        }
        let body = TriggerBody {
            name: None,
            trigger_type: None,
            status: None,
            description: description(request.description)?,
            condition: request.condition.as_ref(),
        };
        let response = RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/spark/v1/apps/:app_id/triggers/:name",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", request.app_id)?)
        .path_param("name", trigger_name(request.name)?)
        .json_body(&body)?
        .without_replay()
        .send_raw()
        .await?;
        write_result(&response)
    }

    /// Enable a trigger once with a user token and `spark:app:write`.
    /// Returns Spark's success flag. This can start execution immediately.
    pub async fn enable(
        &self,
        app_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<bool, LarkError> {
        self.set_enabled(app_id, name, true, option).await
    }

    /// Disable a trigger once with a user token and `spark:app:write`.
    /// Returns Spark's success flag and preserves its configuration.
    pub async fn disable(
        &self,
        app_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<bool, LarkError> {
        self.set_enabled(app_id, name, false, option).await
    }

    async fn set_enabled(
        &self,
        app_id: &str,
        name: &str,
        enabled: bool,
        option: &RequestOption,
    ) -> Result<bool, LarkError> {
        #[derive(Deserialize)]
        struct Outcome {
            success: bool,
        }

        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/spark/v1/apps/:app_id/triggers/:name",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .path_param("name", trigger_name(name)?)
        .json_body(&serde_json::json!({"status":status(enabled)}))?
        .without_replay()
        .send_raw()
        .await?;
        decode_response::<Outcome>(RESOURCE, &response)?
            .map(|outcome| outcome.success)
            .ok_or_else(|| invalid_response(RESOURCE, &response, "missing trigger status result"))
    }
}
