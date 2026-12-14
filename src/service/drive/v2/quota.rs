use serde::Deserialize;

use super::V2;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_json};

/// Per-service usage. Byte counts remain decimal strings to preserve precision.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BusinessQuota {
    /// For example, `ccm`, `im`, `vc` or `mail`.
    pub name: Option<String>,
    pub used: Option<String>,
    pub quota: Option<String>,
    pub unlimited: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct QuotaConfig {
    pub id: Option<String>,
    /// Byte limit as a decimal string.
    pub limit: Option<String>,
    /// Bytes used as a decimal string.
    pub usage: Option<String>,
    /// 1 covers documents, 2 covers all services.
    #[serde(rename = "type")]
    pub type_: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct QuotaDetails {
    pub biz_infos: Option<Vec<BusinessQuota>>,
    pub is_tenant_quota_exceeded: Option<bool>,
    pub user_quota: Option<QuotaConfig>,
    pub department_quota: Option<QuotaConfig>,
}

impl_resp!(GetQuotaDetailsResp, QuotaDetails);

pub struct QuotaDetailsResource<'a> {
    config: &'a Config,
}

impl<'a> V2<'a> {
    /// Access the current user's storage usage and limits.
    pub fn quota_details(&self) -> QuotaDetailsResource<'a> {
        QuotaDetailsResource {
            config: self.file.config,
        }
    }
}

impl QuotaDetailsResource<'_> {
    /// Supply the current user's `user_id` as the quota detail ID.
    /// Requires a user access token with `drive:quota_detail:read_one`.
    /// The service only exposes the caller's usage.
    pub async fn get(
        &self,
        user_id: &str,
        option: &RequestOption,
    ) -> Result<GetQuotaDetailsResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("user_id", user_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/drive/v2/quota_details/:quota_detail_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("quota_detail_id", user_id)
        .send_response::<QuotaDetails, GetQuotaDetailsResp>()
        .await
    }
}
