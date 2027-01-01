use super::V1;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};

/// Request body for query tenant app metrics.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct QueryTenantAppMetricsReqBody {
    /// Up to 20 application namespaces.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub namespaces: Option<Vec<String>>,
    /// Reporting date in YYYY-MM-DD format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}
redacted_debug!(QueryTenantAppMetricsReqBody);

/// Response data for query tenant app metrics.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct QueryTenantAppMetricsRespData {
    /// Metrics.
    #[serde(default)]
    pub metrics: Option<Vec<TenantAppMetrics>>,
}
redacted_debug!(QueryTenantAppMetricsRespData);

/// Tenant app metrics.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct TenantAppMetrics {
    /// Namespace.
    #[serde(default)]
    pub namespace: Option<String>,
    /// Data.
    #[serde(default)]
    pub data: Option<String>,
}
redacted_debug!(TenantAppMetrics);
impl_resp_v2!(
    QueryTenantAppMetricsResp,
    QueryTenantAppMetricsRespData,
    redacted
);

/// Operations for tenant app metrics.
pub struct TenantAppMetricsResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V1<'a> {
    /// Access tenant app metrics operations.
    pub fn tenant_app_metrics(&self) -> TenantAppMetricsResource<'a> {
        TenantAppMetricsResource {
            config: self.app.config,
        }
    }
}

impl TenantAppMetricsResource<'_> {
    /// POST `/open-apis/apaas/v1/tenant_app_metrics/query`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn query(
        &self,
        body: &QueryTenantAppMetricsReqBody,
        option: &RequestOption,
    ) -> Result<QueryTenantAppMetricsResp, LarkError> {
        validate_user_json(self.config, option)?;
        if body.namespaces.as_ref().is_some_and(|ns| ns.len() > 20) {
            return Err(LarkError::out_of_range(
                "namespaces",
                "at most 20 namespaces are supported",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/apaas/v1/tenant_app_metrics/query",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_v2_response::<QueryTenantAppMetricsRespData, QueryTenantAppMetricsResp>()
        .await
    }
}
