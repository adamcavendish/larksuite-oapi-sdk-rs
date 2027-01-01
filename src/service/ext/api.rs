use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::RestRequest;

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AuthenAccessTokenRespBody {
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_in: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub en_name: String,
    #[serde(default)]
    pub avatar_url: String,
    #[serde(default)]
    pub avatar_thumb: String,
    #[serde(default)]
    pub avatar_middle: String,
    #[serde(default)]
    pub avatar_big: String,
    #[serde(default)]
    pub open_id: String,
    #[serde(default)]
    pub union_id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub enterprise_email: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub mobile: String,
    #[serde(default)]
    pub tenant_key: String,
    #[serde(default)]
    pub refresh_expires_in: i64,
    #[serde(default)]
    pub refresh_token: String,
}

redacted_debug!(AuthenAccessTokenRespBody);

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RefreshAuthenAccessTokenRespBody {
    #[serde(default)]
    pub access_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_in: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub en_name: String,
    #[serde(default)]
    pub avatar_url: String,
    #[serde(default)]
    pub avatar_thumb: String,
    #[serde(default)]
    pub avatar_middle: String,
    #[serde(default)]
    pub avatar_big: String,
    #[serde(default)]
    pub open_id: String,
    #[serde(default)]
    pub union_id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub mobile: String,
    #[serde(default)]
    pub tenant_key: String,
    #[serde(default)]
    pub refresh_expires_in: i64,
    #[serde(default)]
    pub refresh_token: String,
}

redacted_debug!(RefreshAuthenAccessTokenRespBody);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AuthenUserInfoRespBody {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub en_name: String,
    #[serde(default)]
    pub avatar_url: String,
    #[serde(default)]
    pub avatar_thumb: String,
    #[serde(default)]
    pub avatar_middle: String,
    #[serde(default)]
    pub avatar_big: String,
    #[serde(default)]
    pub open_id: String,
    #[serde(default)]
    pub union_id: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub enterprise_email: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub mobile: String,
    #[serde(default)]
    pub tenant_key: String,
}

impl_resp!(AuthenAccessTokenResp, AuthenAccessTokenRespBody, redacted);
impl_resp!(
    RefreshAuthenAccessTokenResp,
    RefreshAuthenAccessTokenRespBody,
    redacted
);
impl_resp!(AuthenUserInfoResp, AuthenUserInfoRespBody);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateFileRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<i64>,
}

impl_resp_v2!(CreateFileResp, CreateFileRespData);

pub struct ExtService<'a> {
    pub authen: AuthenExtResource<'a>,
    pub drive_explorer: DriveExplorerExtResource<'a>,
}

impl<'a> ExtService<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self {
            authen: AuthenExtResource { config },
            drive_explorer: DriveExplorerExtResource { config },
        }
    }
}

pub struct AuthenExtResource<'a> {
    config: &'a Config,
}

impl AuthenExtResource<'_> {
    pub async fn access_token(
        &self,
        body: impl Serialize,
        option: &RequestOption,
    ) -> Result<AuthenAccessTokenResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/authen/v1/access_token",
            vec![AccessTokenType::App],
            option,
        )
        .json_body(&body)?
        .send_response::<AuthenAccessTokenRespBody, AuthenAccessTokenResp>()
        .await
    }

    pub async fn refresh_access_token(
        &self,
        body: impl Serialize,
        option: &RequestOption,
    ) -> Result<RefreshAuthenAccessTokenResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/authen/v1/refresh_access_token",
            vec![AccessTokenType::App],
            option,
        )
        .json_body(&body)?
        .send_response::<RefreshAuthenAccessTokenRespBody, RefreshAuthenAccessTokenResp>()
        .await
    }

    pub async fn user_info(&self, option: &RequestOption) -> Result<AuthenUserInfoResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/authen/v1/user_info",
            vec![AccessTokenType::User],
            option,
        )
        .send_response::<AuthenUserInfoRespBody, AuthenUserInfoResp>()
        .await
    }
}

pub struct DriveExplorerExtResource<'a> {
    config: &'a Config,
}

impl DriveExplorerExtResource<'_> {
    pub async fn create_file(
        &self,
        folder_token: &str,
        body: impl Serialize,
        option: &RequestOption,
    ) -> Result<CreateFileResp, LarkError> {
        let path = format!("/open-apis/drive/explorer/v2/file/{folder_token}");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(&body)?
        .send_v2_response::<CreateFileRespData, CreateFileResp>()
        .await
    }
}
