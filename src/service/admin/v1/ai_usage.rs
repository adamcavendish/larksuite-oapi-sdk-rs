//! Tenant AI consumption logs.

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_tenant_json};

/// Inclusive time window and optional filters for one page of AI usage logs.
/// All fields travel in the JSON body.
#[derive(Clone, Serialize)]
#[must_use]
pub struct AiUsageLogQuery {
    date_start: i64,
    date_end: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_size: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    locale: Option<String>,
}
redacted_debug!(AiUsageLogQuery);

impl AiUsageLogQuery {
    /// Unix seconds. The service requires a start within the preceding 90 days.
    /// Equal bounds select a single instant.
    pub fn new(date_start: i64, date_end: i64) -> Self {
        Self {
            date_start,
            date_end,
            page_size: None,
            page_token: None,
            locale: None,
        }
    }

    /// Request 1 to 500 records. The server defaults to 100.
    pub fn page_size(mut self, size: i32) -> Self {
        self.page_size = Some(size);
        self
    }

    /// Pass the opaque token from the previous page without URL encoding.
    pub fn page_token(mut self, token: impl Into<String>) -> Self {
        self.page_token = Some(token.into());
        self
    }

    /// Select `zh-CN` (the service default), `en-US` or `ja-JP`.
    pub fn locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = Some(locale.into());
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.date_start < 0 || self.date_end < self.date_start {
            return Err(LarkError::out_of_range(
                "time_range",
                "expected nonnegative, ordered Unix seconds",
            ));
        }
        if self.page_size.is_some_and(|n| !(1..=500).contains(&n)) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 500",
            ));
        }
        if !matches!(
            self.locale.as_deref(),
            None | Some("zh-CN" | "en-US" | "ja-JP")
        ) {
            return Err(LarkError::unsupported(
                "locale",
                "unsupported AI usage locale",
            ));
        }
        Ok(())
    }
}

/// Scenario identifiers from broadest to most specific.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct BizTypeGroup {
    /// Top-level scenario.
    pub biz_type: Option<String>,
    /// Second-level scenario.
    pub biz1_type: Option<String>,
    /// Third-level scenario.
    pub biz2_type: Option<String>,
}
redacted_debug!(BizTypeGroup);

/// Annotation associated with an AI usage entry.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct AiUsageNote {
    /// Display key.
    pub key_name: Option<String>,
    /// Platform value type.
    pub key_type: Option<i32>,
    /// Annotation content.
    pub value: Option<String>,
}
redacted_debug!(AiUsageNote);

/// A consumption record. Numeric categories retain unknown platform values.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct AiUsageLog {
    /// Log identifier.
    pub id: Option<String>,
    /// Category of the consumer.
    pub entity_type: Option<i32>,
    /// Consuming entity's identifier.
    pub entity_id: Option<String>,
    /// Department associated with this entry.
    pub department_id: Option<String>,
    /// Consumption time in Unix milliseconds.
    pub time: Option<i64>,
    /// Localized scenario description.
    pub scenario_translate: Option<String>,
    /// Scenario hierarchy for each use.
    pub scenarios: Option<Vec<BizTypeGroup>>,
    /// Quota category.
    pub feature_key: Option<i64>,
    /// Usage category such as paid or trial.
    pub usage_type: Option<i32>,
    /// Quota consumed, including fractional units.
    pub used_quota: Option<f64>,
    /// Single note when provided.
    pub notes: Option<AiUsageNote>,
    /// Additional descriptions in server order.
    pub descriptions: Option<Vec<AiUsageNote>>,
}
redacted_debug!(AiUsageLog);

/// One page of tenant usage logs.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct QueryListAiUsageLogRespData {
    /// Consumption entries in server order.
    pub items: Option<Vec<AiUsageLog>>,
    /// Whether another page is available.
    pub has_more: Option<bool>,
    /// Continuation to supply to [AiUsageLogQuery::page_token].
    pub page_token: Option<String>,
}
redacted_debug!(QueryListAiUsageLogRespData);
impl_resp!(
    QueryListAiUsageLogResp,
    QueryListAiUsageLogRespData,
    redacted
);

/// Tenant administration operations for AI usage.
pub struct AiUsageLogResource<'a> {
    pub(super) config: &'a Config,
}

impl AiUsageLogResource<'_> {
    /// Fetch one page with a tenant token. This read uses standard request retries.
    pub async fn query_list(
        &self,
        query: &AiUsageLogQuery,
        option: &RequestOption,
    ) -> Result<QueryListAiUsageLogResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        query.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/admin/v1/ai_usage_log/query_list",
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query)?
        .send_response()
        .await
    }
}
