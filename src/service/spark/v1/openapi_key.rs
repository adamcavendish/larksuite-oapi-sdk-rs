use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::require_app_user;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::{ApiResp, CodeError, CodeErrorInfo};
use crate::service::common::RestRequest;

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
        .map_err(sanitize_request_error)?;
        let data: Option<ListKeyData> = decode_response(&response)?;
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
        .map_err(sanitize_request_error)?;
        let data: Option<GetKeyData> = decode_response(&response)?;
        data.and_then(|data| data.info)
            .map(OpenApiKeyInfo::from)
            .ok_or_else(|| invalid_response(&response, "missing data.info"))
    }
}

fn required_segment<'a>(name: &str, value: &'a str) -> Result<&'a str, LarkError> {
    let value = value.trim();
    if matches!(value, "" | "." | "..") {
        return Err(LarkError::IllegalParam(format!(
            "{name} must be a nonempty ID"
        )));
    }
    Ok(value)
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

#[derive(Deserialize)]
struct KeyEnvelope {
    code: i64,
    data: Option<Value>,
    error: Option<Value>,
}

fn decode_response<T: serde::de::DeserializeOwned>(
    response: &ApiResp,
) -> Result<Option<T>, LarkError> {
    let envelope = serde_json::from_slice::<KeyEnvelope>(&response.raw_body)
        .map_err(|_| invalid_response(response, "invalid response envelope"))?;
    if envelope.code != 0 {
        let body_log_id = envelope
            .error
            .as_ref()
            .and_then(|error| error.get("log_id"))
            .and_then(Value::as_str);
        return Err(platform_error(
            envelope.code,
            response_id(response).or(body_log_id),
        ));
    }
    if !(200..300).contains(&response.status_code) {
        return Err(invalid_response(response, "unexpected HTTP status"));
    }
    envelope
        .data
        .map(serde_json::from_value)
        .transpose()
        .map_err(|_| invalid_response(response, "invalid response data"))
}

fn response_id(response: &ApiResp) -> Option<&str> {
    response.log_id().or_else(|| response.request_id())
}

fn invalid_response(response: &ApiResp, reason: &str) -> LarkError {
    let status = response.status_code;
    let mut message = format!("Spark OpenAPI key response (HTTP {status}): {reason}");
    if let Some(id) = response_id(response) {
        message.push_str(&format!(" (request ID: {id})"));
    }
    LarkError::Http(aioduct::Error::Other(Box::new(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        message,
    ))))
}

fn platform_error(code: i64, id: Option<&str>) -> LarkError {
    CodeError {
        code,
        msg: "Spark OpenAPI key request rejected".into(),
        error: id.map(|id| CodeErrorInfo {
            log_id: Some(id.to_owned()),
            ..Default::default()
        }),
    }
    .into()
}

// The retry layer can surface some business errors before returning an ApiResp.
fn sanitize_request_error(error: LarkError) -> LarkError {
    match error {
        LarkError::Api(error) => platform_error(
            error.code,
            error
                .error
                .as_ref()
                .and_then(|details| details.log_id.as_deref()),
        ),
        other => other,
    }
}
