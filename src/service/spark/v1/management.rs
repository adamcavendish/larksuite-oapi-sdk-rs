//! Spark app usage, product availability and external release decisions.

use serde::{Deserialize, Serialize};

use super::AppResource;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    RestRequest, validate_path_id, validate_tenant_json, validate_user_json,
    validate_user_or_tenant_json,
};

/// Start and end of an app usage query, in Unix seconds.
#[derive(Clone, Copy, Debug)]
pub struct SparkUsageRange {
    start_time: i64,
    end_time: i64,
}

impl SparkUsageRange {
    /// Equal endpoints are permitted.
    pub fn new(start_time: i64, end_time: i64) -> Self {
        Self {
            start_time,
            end_time,
        }
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.end_time < self.start_time {
            return Err(LarkError::conflict(
                "end_time",
                "end_time precedes start_time",
            ));
        }
        Ok(())
    }
}

/// Comparison with the preceding interval of the same length.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkOverviewMetric {
    /// Current count, as supplied by Spark.
    pub value: Option<String>,
    /// Previous count.
    pub prev_value: Option<String>,
    /// Signed change from the previous count.
    pub diff: Option<String>,
    /// Fractional change. The server reports zero for a zero baseline.
    pub ratio: Option<f64>,
}
redacted_debug!(SparkOverviewMetric);

/// App usage across the requested interval.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkAnalyticsOverview {
    /// Active users.
    pub active_users: Option<SparkOverviewMetric>,
    /// New signups.
    pub signups: Option<SparkOverviewMetric>,
    /// Page views.
    pub page_views: Option<SparkOverviewMetric>,
}
redacted_debug!(SparkAnalyticsOverview);
impl_resp!(SparkAnalyticsOverviewResp, SparkAnalyticsOverview, redacted);

/// Daily AI credit consumption.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkCreditUsagePoint {
    /// Start of this day in Unix seconds, as a decimal string.
    pub timestamp: Option<String>,
    /// Daily combined consumption.
    pub credit_usage: Option<f64>,
    /// Daily enterprise consumption.
    pub credit_usage_enterprise: Option<f64>,
    /// Daily personal consumption.
    pub credit_usage_personal: Option<f64>,
}
redacted_debug!(SparkCreditUsagePoint);

/// AI credits consumed by one Spark app.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkCreditUsage {
    /// Combined consumption.
    pub total: Option<f64>,
    /// Daily consumption in ascending time order.
    pub points: Option<Vec<SparkCreditUsagePoint>>,
    /// Enterprise consumption.
    pub total_enterprise: Option<f64>,
    /// Personal consumption.
    pub total_personal: Option<f64>,
}
redacted_debug!(SparkCreditUsage);
impl_resp!(SparkCreditUsageResp, SparkCreditUsage, redacted);

impl AppResource<'_> {
    /// Read counts and changes for an interval in Unix seconds.
    pub async fn analytics_overview(
        &self,
        app_id: &str,
        range: SparkUsageRange,
        option: &RequestOption,
    ) -> Result<SparkAnalyticsOverviewResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("app_id", app_id)?;
        range.validate()?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/analytics/overview",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("app_id", app_id)
        .query("start_time", range.start_time)
        .query("end_time", range.end_time)
        .send_response()
        .await
    }

    /// Read daily AI credit consumption for an interval in Unix seconds.
    pub async fn credit_usage(
        &self,
        app_id: &str,
        range: SparkUsageRange,
        option: &RequestOption,
    ) -> Result<SparkCreditUsageResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("app_id", app_id)?;
        range.validate()?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/credit_usage",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("app_id", app_id)
        .query("start_time", range.start_time)
        .query("end_time", range.end_time)
        .send_response()
        .await
    }
}

/// Product-level permissions for Spark.
pub struct AppAvailableScopeResource<'a> {
    pub(super) config: &'a Config,
}

/// Effective availability for the whole product, including unknown future modes.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct AvailableScopeData {
    /// Current access mode.
    pub available_scope: Option<String>,
    /// Departments included in a partial rule.
    pub department_ids: Option<Vec<String>>,
    /// Users included in a partial rule.
    pub user_ids: Option<Vec<String>>,
}
redacted_debug!(AvailableScopeData);
impl_resp!(AvailableScopeResp, AvailableScopeData, redacted);
impl_resp!(UpdateAvailableScopeResp, crate::JsonValue, redacted);

/// How Spark interprets the user and department lists.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum AvailableScopeMode {
    /// Allow all users.
    AllowAll,
    /// Deny all users.
    DenyAll,
    /// Allow selected departments and users.
    AllowPart,
    /// Deny selected departments and users.
    DenyPart,
}

/// Set product availability. Omitted lists and explicit empty lists are distinct.
#[derive(Clone, Serialize)]
#[must_use]
pub struct AvailableScopeUpdate {
    available_scope: AvailableScopeMode,
    #[serde(skip_serializing_if = "Option::is_none")]
    department_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    user_ids: Option<Vec<String>>,
}
redacted_debug!(AvailableScopeUpdate);

impl AvailableScopeUpdate {
    /// Choose the scope mode explicitly.
    pub fn new(available_scope: AvailableScopeMode) -> Self {
        Self {
            available_scope,
            department_ids: None,
            user_ids: None,
        }
    }

    /// Select departments for a partial rule.
    pub fn department_ids(mut self, ids: Vec<String>) -> Self {
        self.department_ids = Some(ids);
        self
    }

    /// Select users for a partial rule.
    pub fn user_ids(mut self, ids: Vec<String>) -> Self {
        self.user_ids = Some(ids);
        self
    }
}

impl AppAvailableScopeResource<'_> {
    /// Read effective product permissions with a user token.
    pub async fn get(&self, option: &RequestOption) -> Result<AvailableScopeResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/available_scope",
            vec![AccessTokenType::User],
            option,
        )
        .send_response()
        .await
    }

    /// Change product permissions once, with a user token.
    pub async fn update(
        &self,
        body: &AvailableScopeUpdate,
        option: &RequestOption,
    ) -> Result<UpdateAvailableScopeResp, LarkError> {
        validate_user_json(self.config, option)?;
        if matches!(
            body.available_scope,
            AvailableScopeMode::AllowAll | AvailableScopeMode::DenyAll
        ) && (body.department_ids.is_some() || body.user_ids.is_some())
        {
            return Err(LarkError::conflict(
                "scope",
                "member lists require a partial scope",
            ));
        }
        if body
            .department_ids
            .iter()
            .chain(&body.user_ids)
            .flatten()
            .any(|id| id.trim().is_empty())
        {
            return Err(LarkError::invalid(
                "scope_ids",
                "scope IDs must be nonblank",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/spark/v1/available_scope",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_response()
        .await
    }
}

/// Decision for one pending release node.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ReleaseAction {
    /// Allow the pipeline to continue.
    Approve,
    /// Reject the release.
    Reject,
    /// Withdraw the release.
    Cancel,
}

/// Audit details stored on the release node.
#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
#[must_use]
pub struct ReleaseNodeResult {
    /// HTTP(S) approval link, up to 2,048 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_url: Option<String>,
    /// Operator identifier, up to 128 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator: Option<String>,
    /// Review comment, up to 1,024 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}
redacted_debug!(ReleaseNodeResult);

impl ReleaseNodeResult {
    /// Start with no audit fields.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the review link shown to developers.
    pub fn approval_url(mut self, url: impl Into<String>) -> Self {
        self.approval_url = Some(url.into());
        self
    }

    /// Record the operator verbatim.
    pub fn operator(mut self, operator: impl Into<String>) -> Self {
        self.operator = Some(operator.into());
        self
    }

    /// Record a decision reason or review progress.
    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.approval_url.as_ref().is_some_and(|link| {
            link.chars().count() > 2048
                || !url::Url::parse(link)
                    .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
        }) {
            return Err(LarkError::invalid_parameter("approval_url"));
        }
        if self
            .operator
            .as_ref()
            .is_some_and(|operator| operator.chars().count() > 128)
            || self
                .message
                .as_ref()
                .is_some_and(|message| message.chars().count() > 1024)
        {
            return Err(LarkError::out_of_range(
                "result",
                "release result exceeds field limits",
            ));
        }
        Ok(())
    }
}

/// Update one specific node instance from a release webhook.
#[derive(Clone, Serialize)]
#[must_use]
pub struct ReleaseNodeUpdate {
    node_task_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<ReleaseAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<ReleaseNodeResult>,
}
redacted_debug!(ReleaseNodeUpdate);

impl ReleaseNodeUpdate {
    /// Use the webhook's `data.node_task_id` for the exact task instance.
    pub fn new(node_task_id: impl Into<String>) -> Self {
        Self {
            node_task_id: node_task_id.into(),
            action: None,
            result: None,
        }
    }

    /// Decide the node. Omit for a result-only update.
    pub fn action(mut self, action: ReleaseAction) -> Self {
        self.action = Some(action);
        self
    }

    /// Write the latest audit result.
    pub fn result(mut self, result: ReleaseNodeResult) -> Self {
        self.result = Some(result);
        self
    }
}

/// State of the affected node. The pipeline may have other pending nodes.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct UpdateAppReleaseData {
    /// App ID.
    pub app_id: Option<String>,
    /// Release ID.
    pub release_id: Option<String>,
    /// Target node task ID.
    pub node_task_id: Option<String>,
    /// Node name, such as `build` or `deploy`.
    pub node: Option<String>,
    /// Node state, such as `PENDING` or `APPROVED`.
    pub node_status: Option<String>,
    /// Stored audit details.
    pub result: Option<ReleaseNodeResult>,
}
redacted_debug!(UpdateAppReleaseData);
impl_resp!(UpdateAppReleaseResp, UpdateAppReleaseData, redacted);

impl AppResource<'_> {
    /// Update a pending release node with a tenant token. Sends once.
    pub async fn update_release(
        &self,
        app_id: &str,
        release_id: &str,
        body: &ReleaseNodeUpdate,
        option: &RequestOption,
    ) -> Result<UpdateAppReleaseResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        validate_path_id("app_id", app_id)?;
        validate_path_id("release_id", release_id)?;
        if body.node_task_id.trim().is_empty() || (body.action.is_none() && body.result.is_none()) {
            return Err(LarkError::missing(
                "node_task_id",
                "provide node_task_id and action or result",
            ));
        }
        if let Some(result) = &body.result {
            result.validate()?;
        }
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/spark/v1/apps/:app_id/releases/:release_id",
            vec![AccessTokenType::Tenant],
            option,
        )
        .path_param("app_id", app_id)
        .path_param("release_id", release_id)
        .without_replay()
        .json_body(body)?
        .send_response()
        .await
    }
}
