use std::fmt;

use serde::{Deserialize, Serialize};

use super::sensitive_response::{decode_response, invalid_response, required_segment};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest, validate_user_json};
use crate::transport::SensitiveResource;

mod condition;
mod webhook;
mod write;

pub use condition::{AutomationApprovalEvent, AutomationCondition, AutomationRecordEvent};
pub use webhook::{AutomationWebhookEnvironment, IssuedWebhookToken, IssuedWebhookUrl};
pub use write::{
    AutomationTriggerWriteResult, CreateAutomationTriggerRequest, UpdateAutomationTriggerRequest,
};

const RESOURCE: SensitiveResource = SensitiveResource::AutomationTrigger;

/// Trigger kinds accepted by the list filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum AutomationTriggerType {
    Cron,
    RecordChange,
    Webhook,
    FeishuApproval,
}

impl AutomationTriggerType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Cron => "cron",
            Self::RecordChange => "record_change",
            Self::Webhook => "webhook",
            Self::FeishuApproval => "feishu_approval",
        }
    }
}

/// Filter and cursor for one page of a Spark app's automation triggers.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListAutomationTriggersQuery<'a> {
    pub app_id: &'a str,
    pub trigger_type: Option<AutomationTriggerType>,
    pub page: PageQuery<'a>,
}

impl<'a> ListAutomationTriggersQuery<'a> {
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            trigger_type: None,
            page: PageQuery::default(),
        }
    }

    pub fn trigger_type(mut self, value: impl Into<Option<AutomationTriggerType>>) -> Self {
        self.trigger_type = value.into();
        self
    }

    /// Request between 1 and 100 results. Omit to use Spark's default.
    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page = self.page.page_size(value);
        self
    }

    /// Pass the previous response's cursor back unchanged.
    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page = self.page.page_token(value);
        self
    }
}

/// One page of automation trigger configurations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct AutomationTriggersPage {
    pub items: Vec<AutomationTrigger>,
    pub has_more: bool,
    /// Opaque cursor from `page_token` or its `next_page_token` fallback.
    pub page_token: Option<String>,
}

/// Readable metadata and configuration for a Spark automation trigger.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct AutomationTrigger {
    pub name: String,
    pub description: Option<String>,
    /// Platform trigger type. Future values are preserved.
    pub trigger_type: String,
    /// Platform status (for example, `enabled` or `disabled`).
    pub status: Option<String>,
    pub trigger_condition: Option<AutomationTriggerCondition>,
}

/// Readable conditions for cron, record-change, webhook, or approval triggers.
/// Only fields returned for the applicable trigger are populated.
#[derive(Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct AutomationTriggerCondition {
    pub cron: Option<String>,
    pub timezone: Option<String>,
    pub table: Option<String>,
    pub event: Option<String>,
    pub fields: Option<Vec<String>>,
    pub white_ip_list: Option<Vec<String>>,
    pub token_enabled: Option<bool>,
    pub event_type: Option<String>,
    pub approval_code: Option<String>,
    #[serde(rename = "status")]
    pub approval_statuses: Option<Vec<String>>,
    #[serde(skip_serializing)]
    preview_url: Option<String>,
    #[serde(skip_serializing)]
    runtime_url: Option<String>,
}

impl AutomationTriggerCondition {
    /// The webhook invocation URL for preview, when returned by Spark.
    pub fn preview_url(&self) -> Option<&str> {
        self.preview_url.as_deref()
    }

    /// The webhook invocation URL for runtime, when returned by Spark.
    pub fn runtime_url(&self) -> Option<&str> {
        self.runtime_url.as_deref()
    }
}

impl fmt::Debug for AutomationTriggerCondition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AutomationTriggerCondition")
            .field("cron", &self.cron)
            .field("timezone", &self.timezone)
            .field("table", &self.table)
            .field("event", &self.event)
            .field("fields", &self.fields)
            .field("white_ip_list", &self.white_ip_list)
            .field("token_enabled", &self.token_enabled)
            .field("event_type", &self.event_type)
            .field("approval_code", &self.approval_code)
            .field("approval_statuses", &self.approval_statuses)
            .finish_non_exhaustive()
    }
}

/// Read and manage automation triggers for a Spark app.
pub struct AutomationResource<'a> {
    pub(super) config: &'a Config,
}

impl AutomationResource<'_> {
    /// List one page of triggers with a user token and the `spark:app:read` scope.
    pub async fn list(
        &self,
        query: &ListAutomationTriggersQuery<'_>,
        option: &RequestOption,
    ) -> Result<AutomationTriggersPage, LarkError> {
        validate_user_json(self.config, option)?;
        if query
            .page
            .page_size
            .is_some_and(|size| !(1..=100).contains(&size))
        {
            return Err(LarkError::IllegalParam(
                "page_size must be between 1 and 100".into(),
            ));
        }

        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/triggers",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", query.app_id)?)
        .query(
            "trigger_type",
            query.trigger_type.map(AutomationTriggerType::as_str),
        )
        .page_query(query.page)
        .send_raw()
        .await?;

        let data: ListData = decode_response(RESOURCE, &response)?
            .ok_or_else(|| invalid_response(RESOURCE, &response, "missing data"))?;
        let page_token = data
            .page_token
            .filter(|token| !token.is_empty())
            .or_else(|| data.next_page_token.filter(|token| !token.is_empty()));
        Ok(AutomationTriggersPage {
            items: data.items.unwrap_or_default(),
            has_more: data.has_more,
            page_token,
        })
    }

    /// Get a named trigger with a user token and the `spark:app:read` scope.
    pub async fn get(
        &self,
        app_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<AutomationTrigger, LarkError> {
        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/triggers/:name",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .path_param("name", required_segment("name", name)?)
        .send_raw()
        .await?;

        let data: Option<GetData> = decode_response(RESOURCE, &response)?;
        data.and_then(|data| data.trigger)
            .ok_or_else(|| invalid_response(RESOURCE, &response, "missing data.trigger"))
    }
}

#[derive(Deserialize)]
struct ListData {
    items: Option<Vec<AutomationTrigger>>,
    #[serde(default)]
    has_more: bool,
    page_token: Option<String>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct GetData {
    trigger: Option<AutomationTrigger>,
}
