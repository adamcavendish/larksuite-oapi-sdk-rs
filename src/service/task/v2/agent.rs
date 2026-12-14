use serde::{Deserialize, Serialize};

use super::V2;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{EmptyRespV2, RestRequest, validate_json_options};
use crate::{JsonValue, transport};

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct TaskAgent {
    pub app_id: Option<String>,
    pub app_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RegisterAgentData {
    pub agent: Option<TaskAgent>,
}

impl_resp_v2!(RegisterAgentResp, RegisterAgentData);

#[derive(Serialize)]
struct AgentProfile<'a> {
    profile_content: &'a str,
}

/// An entry in a task agent's execution history.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct TaskStep<'a> {
    pub content: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<i64>,
}

impl<'a> TaskStep<'a> {
    pub fn new(content: &'a str) -> Self {
        Self {
            content,
            quote: None,
            timestamp: None,
        }
    }

    pub fn quote(mut self, quote: &'a str) -> Self {
        self.quote = Some(quote);
        self
    }

    /// Send the timestamp as a JSON integer, in the range 1..=9_776_254_798_779_000.
    pub fn timestamp(mut self, timestamp: i64) -> Self {
        self.timestamp = Some(timestamp);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.content.trim().is_empty() {
            return Err(LarkError::IllegalParam(
                "task step content is required".into(),
            ));
        }
        if self
            .timestamp
            .is_some_and(|ts| !(1..=9_776_254_798_779_000).contains(&ts))
        {
            return Err(LarkError::IllegalParam(
                "task step timestamp out of range".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct AppendTaskStepsReqBody<'a> {
    pub task_guid: &'a str,
    pub task_steps: &'a [TaskStep<'a>],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idempotent_key: Option<&'a str>,
}

impl<'a> AppendTaskStepsReqBody<'a> {
    pub fn new(task_guid: &'a str, task_steps: &'a [TaskStep<'a>]) -> Self {
        Self {
            task_guid,
            task_steps,
            idempotent_key: None,
        }
    }

    /// Reuse this value only when resubmitting the same batch.
    pub fn idempotent_key(mut self, key: &'a str) -> Self {
        self.idempotent_key = Some(key);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.task_guid.trim().is_empty() || self.task_steps.is_empty() {
            return Err(LarkError::IllegalParam(
                "task_guid and task_steps are required".into(),
            ));
        }
        if self.idempotent_key.is_some_and(|key| key.trim().is_empty()) {
            return Err(LarkError::IllegalParam(
                "idempotent_key cannot be blank".into(),
            ));
        }
        for step in self.task_steps {
            step.validate()?;
        }
        Ok(())
    }
}

pub struct TaskAgentResource<'a> {
    config: &'a Config,
}

impl<'a> V2<'a> {
    /// Access the app's task agent. All operations require a tenant token
    /// and send one write without automatic retries or redirects.
    pub fn agent(&self) -> TaskAgentResource<'a> {
        TaskAgentResource {
            config: self.task.config,
        }
    }
}

impl TaskAgentResource<'_> {
    fn write_request<'a>(
        &'a self,
        path: &'static str,
        option: &'a RequestOption,
    ) -> Result<RestRequest<'a>, LarkError> {
        validate_json_options(self.config, option)?;
        if option
            .tenant_access_token
            .as_deref()
            .map_or(!transport::uses_managed_tokens(self.config), |token| {
                token.trim().is_empty()
            })
        {
            return Err(LarkError::IllegalParam(
                "a tenant access token is required".into(),
            ));
        }
        Ok(RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .without_replay())
    }

    /// Call the task agent registration endpoint with no request body.
    /// Check the registration state before retrying an ambiguous result.
    pub async fn register(&self, option: &RequestOption) -> Result<RegisterAgentResp, LarkError> {
        self.write_request("/open-apis/task/v2/agent/register_agent", option)?
            .send_v2_response::<RegisterAgentData, RegisterAgentResp>()
            .await
    }

    /// Replace the agent's profile content. An empty string is sent explicitly.
    pub async fn update_profile(
        &self,
        profile_content: &str,
        option: &RequestOption,
    ) -> Result<EmptyRespV2, LarkError> {
        self.write_request("/open-apis/task/v2/agent/update_agent_profile", option)?
            .json_body(&AgentProfile { profile_content })?
            .send_v2_response::<JsonValue, EmptyRespV2>()
            .await
    }

    /// Append entries in order with `task:task:write` or `task:task:writeonly`.
    /// A supplied idempotency key does not enable automatic retries.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::task::v2::{AppendTaskStepsReqBody, TaskStep};
    /// # async fn example(client: &LarkClient, guid: &str, option: &RequestOption) -> Result<(), LarkError> {
    /// let entries = [TaskStep::new("Checked the invoice").quote("Verify amount")];
    /// let body = AppendTaskStepsReqBody::new(guid, &entries).idempotent_key("invoice-123");
    /// client.task_v2().agent().append_task_steps(&body, option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn append_task_steps(
        &self,
        body: &AppendTaskStepsReqBody<'_>,
        option: &RequestOption,
    ) -> Result<EmptyRespV2, LarkError> {
        body.validate()?;
        self.write_request(
            "/open-apis/task/v2/agent_task_step_info/append_task_steps",
            option,
        )?
        .json_body(body)?
        .send_v2_response::<JsonValue, EmptyRespV2>()
        .await
    }
}
