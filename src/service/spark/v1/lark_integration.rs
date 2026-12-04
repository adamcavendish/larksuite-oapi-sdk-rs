use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

use super::require_app_user;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::{ApiResp, CodeError, RawResponse};
use crate::service::common::{EmptyResp, PageQuery, RestRequest};

/// Search and pagination for Feishu/Lark apps visible to the calling user.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct ListBindableLarkAppsQuery<'a> {
    pub keyword: Option<&'a str>,
    pub page: PageQuery<'a>,
}

impl<'a> ListBindableLarkAppsQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn keyword(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.keyword = value.into();
        self
    }

    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }
}

/// A self-built Feishu/Lark app available to bind to a Spark app.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct BindableLarkApp {
    pub lark_app_id: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub app_status: Option<String>,
    pub console_url: Option<String>,
}

/// One page of bindable apps.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct BindableLarkAppsPage {
    #[serde(default, deserialize_with = "deserialize_apps")]
    pub apps: Vec<BindableLarkApp>,
    #[serde(default)]
    pub has_more: bool,
    /// Opaque cursor to pass back unchanged when requesting the next page.
    pub page_token: Option<String>,
}

/// Feishu/Lark app binding reported for a single Spark environment.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct LarkAppBinding {
    pub lark_app_id: Option<String>,
    pub name: Option<String>,
    pub app_status: Option<String>,
    /// A false value can also mean the platform could not check the secret.
    pub secret_valid: Option<bool>,
    /// The empty string indicates no audit status. Missing and unknown values are preserved.
    pub audit_status: Option<String>,
    pub bound_by: Option<String>,
    /// Unix epoch milliseconds. Both JSON integers and decimal strings are accepted.
    #[serde(default, deserialize_with = "deserialize_bound_at")]
    pub bound_at: Option<i64>,
}

/// The development and published bindings of a Spark app.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct LarkIntegrationState {
    pub dev: Option<LarkAppBinding>,
    pub online: Option<LarkAppBinding>,
    pub consistent: Option<bool>,
    /// A development binding change is waiting for a Spark release.
    pub has_unpublished_change: Option<bool>,
}

/// The development environment and binding returned by a bind request.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct BindLarkAppData {
    /// Environment reported by the platform. When present, normally `dev`.
    pub env: Option<String>,
    pub binding: Option<LarkAppBinding>,
}

/// Typed response with Spark's HTTP and platform metadata.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct LarkIntegrationResp<T> {
    pub api_resp: ApiResp,
    pub code_error: CodeError,
    pub data: Option<T>,
}

impl<T> LarkIntegrationResp<T> {
    pub fn success(&self) -> bool {
        self.code_error.success()
    }
}

/// Inspect and change Feishu/Lark app bindings for Spark apps.
pub struct LarkIntegrationResource<'a> {
    pub(super) config: &'a Config,
}

impl LarkIntegrationResource<'_> {
    /// List one page of bindable apps with a user token and the `spark:app:read` scope.
    pub async fn list(
        &self,
        query: &ListBindableLarkAppsQuery<'_>,
        option: &RequestOption,
    ) -> Result<LarkIntegrationResp<BindableLarkAppsPage>, LarkError> {
        require_app_user(option)?;
        if query.page.page_size.is_some_and(|size| size < 1) {
            return Err(LarkError::IllegalParam("page_size must be positive".into()));
        }

        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/feishu-integration/available-apps",
            vec![AccessTokenType::User],
            option,
        )
        .query(
            "keyword",
            query.keyword.filter(|keyword| !keyword.is_empty()),
        )
        .page_query(query.page)
        .send_raw()
        .await?;
        decode_response(response)
    }

    /// Read development and published bindings with a user token and the `spark:app:read` scope.
    pub async fn get(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<LarkIntegrationResp<LarkIntegrationState>, LarkError> {
        require_app_user(option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/feishu-integration",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", require_app_id(app_id)?)
        .send_raw()
        .await?;
        decode_response(response)
    }

    /// Bind a self-built Feishu/Lark app to the Spark development environment.
    ///
    /// Requires a user token with `spark:app:write`. Replacing a binding requires
    /// a separate unbind first. If the outcome is unclear, call
    /// [Self::get] before attempting another write.
    pub async fn bind(
        &self,
        app_id: &str,
        lark_app_id: &str,
        option: &RequestOption,
    ) -> Result<LarkIntegrationResp<BindLarkAppData>, LarkError> {
        require_app_user(option)?;
        let app_id = require_app_id(app_id)?;
        let lark_app_id = lark_app_id.trim();
        if lark_app_id.strip_prefix("cli_").is_none_or(str::is_empty) {
            return Err(LarkError::IllegalParam(
                "lark_app_id must be a Feishu/Lark app client ID starting with cli_".into(),
            ));
        }
        #[derive(Serialize)]
        struct BindBody<'a> {
            lark_app_id: &'a str,
        }

        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/feishu-integration/bindings",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&BindBody { lark_app_id })?
        .send_raw_without_replay()
        .await?;
        decode_response(response)
    }

    /// Remove the development binding with a user token and `spark:app:write`.
    ///
    /// The published binding updates on a subsequent Spark release. If the
    /// outcome is unclear, call [Self::get] before attempting another write.
    pub async fn unbind(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        require_app_user(option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/spark/v1/apps/:app_id/feishu-integration/bindings",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", require_app_id(app_id)?)
        .send_raw_without_replay()
        .await?;
        let raw = decode_envelope(&response)?;
        Ok(EmptyResp {
            api_resp: response,
            code_error: raw.code_error,
        })
    }
}

fn require_app_id(app_id: &str) -> Result<&str, LarkError> {
    let app_id = app_id.trim();
    if app_id.strip_prefix("app_").is_none_or(str::is_empty) {
        return Err(LarkError::IllegalParam(
            "app_id must be a Spark app ID starting with app_".into(),
        ));
    }
    Ok(app_id)
}

fn decode_response<T: DeserializeOwned>(
    api_resp: ApiResp,
) -> Result<LarkIntegrationResp<T>, LarkError> {
    let raw = decode_envelope(&api_resp)?;
    Ok(LarkIntegrationResp {
        api_resp,
        code_error: raw.code_error,
        data: raw.data.map(serde_json::from_value).transpose()?,
    })
}

fn decode_envelope(api_resp: &ApiResp) -> Result<RawResponse<serde_json::Value>, LarkError> {
    let status = http::StatusCode::from_u16(api_resp.status_code)
        .unwrap_or(http::StatusCode::INTERNAL_SERVER_ERROR);
    // An error envelope can carry data unrelated to the success schema.
    match serde_json::from_slice::<RawResponse<serde_json::Value>>(&api_resp.raw_body) {
        Ok(mut raw) if !raw.code_error.success() => {
            if let Some(log_id) = api_resp.log_id().filter(|id| !id.is_empty()) {
                let info = raw.code_error.error.get_or_insert_with(Default::default);
                if info.log_id.as_deref().is_none_or(str::is_empty) {
                    info.log_id = Some(log_id.to_owned());
                }
            }
            Err(raw.code_error.into())
        }
        _ if !status.is_success() => Err(aioduct::Error::Status(status).into()),
        result => result.map_err(LarkError::from),
    }
}

fn deserialize_apps<'de, D>(deserializer: D) -> Result<Vec<BindableLarkApp>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

fn deserialize_bound_at<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum WireTimestamp {
        Integer(i64),
        String(String),
    }

    match Option::deserialize(deserializer)? {
        Some(WireTimestamp::Integer(value)) => Ok(Some(value)),
        Some(WireTimestamp::String(value)) => {
            value.parse().map(Some).map_err(serde::de::Error::custom)
        }
        None => Ok(None),
    }
}
