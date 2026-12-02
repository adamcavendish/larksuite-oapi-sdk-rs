use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::require_app_user;
use super::sensitive_response::{
    decode_response, invalid_response, platform_error, required_segment,
};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::RestRequest;

const RESOURCE: &str = "Spark OpenAPI key";

/// One page of Spark OpenAPI keys. Omitted paging fields use server defaults.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListOpenApiKeysQuery<'a> {
    pub app_id: &'a str,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl<'a> ListOpenApiKeysQuery<'a> {
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            limit: None,
            offset: None,
        }
    }

    pub fn limit(mut self, value: impl Into<Option<u32>>) -> Self {
        self.limit = value.into();
        self
    }

    pub fn offset(mut self, value: impl Into<Option<u32>>) -> Self {
        self.offset = value.into();
        self
    }
}

/// Public metadata about an app's OpenAPI key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct OpenApiKeyInfo {
    pub api_key_id: String,
    pub name: String,
    /// Platform status. Enabled is 1 and disabled is 0.
    pub status: i64,
    /// Masked preview derived from the key returned by Spark.
    pub key_preview: String,
}

/// Read OpenAPI key metadata for a Spark app.
pub struct OpenApiKeyResource<'a> {
    pub(super) config: &'a Config,
}

impl OpenApiKeyResource<'_> {
    /// List a page of redacted keys with a user token and the `spark:app:read` scope.
    pub async fn list(
        &self,
        query: &ListOpenApiKeysQuery<'_>,
        option: &RequestOption,
    ) -> Result<Vec<OpenApiKeyInfo>, LarkError> {
        require_app_user(option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/oapi_apikeys",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", query.app_id)?)
        .query("limit", query.limit)
        .query("offset", query.offset)
        .send_raw()
        .await
        .map_err(sanitize_key_error)?;
        let data: Option<ListKeyData> =
            decode_response(RESOURCE, &response).map_err(sanitize_key_error)?;
        let infos = data.and_then(|data| data.infos).unwrap_or_default();
        Ok(infos.into_iter().map(OpenApiKeyInfo::from).collect())
    }

    /// Get redacted key details with a user token and the `spark:app:read` scope.
    pub async fn get(
        &self,
        app_id: &str,
        key_id: &str,
        option: &RequestOption,
    ) -> Result<OpenApiKeyInfo, LarkError> {
        require_app_user(option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/oapi_apikeys/:key_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .path_param("key_id", required_segment("key_id", key_id)?)
        .send_raw()
        .await
        .map_err(sanitize_key_error)?;
        let data: Option<GetKeyData> =
            decode_response(RESOURCE, &response).map_err(sanitize_key_error)?;
        data.and_then(|data| data.info)
            .map(OpenApiKeyInfo::from)
            .ok_or_else(|| invalid_response(RESOURCE, &response, "missing data.info"))
    }
}

#[derive(Deserialize)]
struct ListKeyData {
    infos: Option<Vec<WireKeyInfo>>,
}

#[derive(Deserialize)]
struct GetKeyData {
    info: Option<WireKeyInfo>,
}

#[derive(Deserialize)]
struct WireKeyInfo {
    api_key_id: String,
    name: String,
    status: i64,
    api_key: Option<Value>,
}

impl From<WireKeyInfo> for OpenApiKeyInfo {
    fn from(wire: WireKeyInfo) -> Self {
        let key = wire.api_key.as_ref().and_then(Value::as_str).unwrap_or("");
        let key_preview = match key.char_indices().rev().nth(3) {
            Some((start, _)) if start > 0 => format!("****{}", &key[start..]),
            _ => "****".into(),
        };
        Self {
            api_key_id: wire.api_key_id,
            name: wire.name,
            status: wire.status,
            key_preview,
        }
    }
}

// Keep the same public error summary for business errors from transport and decoding.
fn sanitize_key_error(error: LarkError) -> LarkError {
    match error {
        LarkError::Api(error) => platform_error(
            error.code,
            error
                .error
                .as_ref()
                .and_then(|details| details.log_id.as_deref()),
            format!("{RESOURCE} request rejected"),
        ),
        other => other,
    }
}
