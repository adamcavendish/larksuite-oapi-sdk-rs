use super::UserResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_or_tenant_json};

/// Request body for basic batch user.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct BasicBatchUserReqBody {
    /// User IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_ids: Option<Vec<String>>,
}
redacted_debug!(BasicBatchUserReqBody);

/// Response data for basic batch user.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct BasicBatchUserRespData {
    /// Users.
    #[serde(default)]
    pub users: Option<Vec<BasicUser>>,
}
redacted_debug!(BasicBatchUserRespData);

/// Basic user.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct BasicUser {
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Localized name.
    #[serde(default)]
    pub i18n_name: Option<I18nName>,
}
redacted_debug!(BasicUser);

/// Localized name.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct I18nName {
    /// Zh cn.
    #[serde(default)]
    pub zh_cn: Option<String>,
    /// Ja jp.
    #[serde(default)]
    pub ja_jp: Option<String>,
    /// En us.
    #[serde(default)]
    pub en_us: Option<String>,
}
redacted_debug!(I18nName);
impl_resp!(BasicBatchUserResp, BasicBatchUserRespData, redacted);

impl UserResource<'_> {
    /// POST `/open-apis/contact/v3/users/basic_batch`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn basic_batch(
        &self,
        user_id_type: Option<&str>,
        body: &BasicBatchUserReqBody,
        option: &RequestOption,
    ) -> Result<BasicBatchUserResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/contact/v3/users/basic_batch",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_response::<BasicBatchUserRespData, BasicBatchUserResp>()
        .await
    }
}
