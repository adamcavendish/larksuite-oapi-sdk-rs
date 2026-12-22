//! Spark app OpenAPI key issuance, scope changes and revocation.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::super::sensitive_response::{decode_response, invalid_response, required_segment};
use super::{OpenApiKeyInfo, OpenApiKeyResource, key_metadata};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{RestRequest, validate_user_json};
use crate::transport::SensitiveResource;

/// One application route from the app's OpenAPI description.
#[derive(Clone, Copy, Serialize)]
pub struct OpenApiKeyRoute<'a> {
    http_method: &'a str,
    http_path: &'a str,
}

impl<'a> OpenApiKeyRoute<'a> {
    /// Grant GET, POST, PUT, PATCH or DELETE on one `/openapi/` path.
    /// The method must be uppercase and the path must not contain `..` or `//`.
    pub fn new(method: &'a str, path: &'a str) -> Result<Self, LarkError> {
        if !matches!(method, "GET" | "POST" | "PUT" | "PATCH" | "DELETE") {
            return Err(LarkError::IllegalParam(
                "unsupported OpenAPI key method".into(),
            ));
        }
        if !path.starts_with("/openapi/")
            || path.contains("..")
            || path.contains("//")
            || path.contains(char::is_whitespace)
        {
            return Err(LarkError::IllegalParam("invalid OpenAPI key route".into()));
        }
        Ok(Self {
            http_method: method,
            http_path: path,
        })
    }
}

/// Access to all application routes or an explicit list of method and path pairs.
#[derive(Clone, Copy, Serialize)]
pub struct OpenApiKeyScope<'a> {
    allow_all: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    http_infos: Option<&'a [OpenApiKeyRoute<'a>]>,
}

impl<'a> OpenApiKeyScope<'a> {
    /// Grant access to every OpenAPI route of this application.
    pub fn all() -> Self {
        Self {
            allow_all: true,
            http_infos: None,
        }
    }

    /// Send `allow_all: false` and the exact list of granted routes, even if empty.
    pub fn routes(routes: &'a [OpenApiKeyRoute<'a>]) -> Self {
        Self {
            allow_all: false,
            http_infos: Some(routes),
        }
    }
}

#[derive(Default, Serialize)]
struct Config<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    request_scope: Option<OpenApiKeyScope<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_allow_access_preview: Option<bool>,
}

impl Config<'_> {
    fn is_empty(&self) -> bool {
        self.request_scope.is_none() && self.is_allow_access_preview.is_none()
    }
}

#[derive(Default, Serialize)]
struct KeyBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Config::is_empty")]
    config: Config<'a>,
}

impl KeyBody<'_> {
    fn validate(&self) -> Result<(), LarkError> {
        if self.name == Some("") {
            return Err(LarkError::IllegalParam(
                "a nonblank key name is required".into(),
            ));
        }
        if self.name.is_none() && self.config.is_empty() {
            return Err(LarkError::IllegalParam(
                "a key update must change at least one field".into(),
            ));
        }
        Ok(())
    }
}

/// Issue a new key. Omitted settings use Spark's defaults.
#[must_use]
pub struct CreateOpenApiKeyRequest<'a> {
    app_id: &'a str,
    body: KeyBody<'a>,
}

impl<'a> CreateOpenApiKeyRequest<'a> {
    /// Name a new key for the application.
    pub fn new(app_id: &'a str, name: &'a str) -> Self {
        Self {
            app_id,
            body: KeyBody {
                name: Some(name.trim()),
                ..Default::default()
            },
        }
    }

    /// Set the routes the new key may access.
    pub fn scope(mut self, scope: OpenApiKeyScope<'a>) -> Self {
        self.body.config.request_scope = Some(scope);
        self
    }

    /// Explicitly allow or deny access to the preview environment.
    pub fn allow_preview(mut self, allow: bool) -> Self {
        self.body.config.is_allow_access_preview = Some(allow);
        self
    }
}

/// Change a key's name or access policy without sending a status change.
#[must_use]
pub struct UpdateOpenApiKeyRequest<'a> {
    app_id: &'a str,
    key_id: &'a str,
    body: KeyBody<'a>,
}

impl<'a> UpdateOpenApiKeyRequest<'a> {
    /// Select a key. Set at least one field before submitting.
    pub fn new(app_id: &'a str, key_id: &'a str) -> Self {
        Self {
            app_id,
            key_id,
            body: KeyBody::default(),
        }
    }

    /// Set a nonblank name.
    pub fn name(mut self, name: &'a str) -> Self {
        self.body.name = Some(name.trim());
        self
    }

    /// Replace the key's route permissions.
    pub fn scope(mut self, scope: OpenApiKeyScope<'a>) -> Self {
        self.body.config.request_scope = Some(scope);
        self
    }

    /// Explicitly allow or deny access to the preview environment.
    pub fn allow_preview(mut self, allow: bool) -> Self {
        self.body.config.is_allow_access_preview = Some(allow);
        self
    }
}

/// A newly issued credential. Debug output and serialization omit the secret.
#[derive(Serialize)]
#[non_exhaustive]
pub struct IssuedOpenApiKey {
    /// Platform identifier for subsequent key management operations.
    pub api_key_id: String,
    #[serde(skip)]
    api_key: String,
}

impl IssuedOpenApiKey {
    /// Borrow the secret for secure storage. Later metadata reads cannot recover it.
    pub fn api_key(&self) -> &str {
        &self.api_key
    }
}

impl fmt::Debug for IssuedOpenApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssuedOpenApiKey").finish_non_exhaustive()
    }
}

#[derive(Default, Deserialize)]
struct Credentials {
    api_key_id: Option<String>,
    api_key: Option<String>,
}

#[derive(Deserialize)]
struct Issuance {
    #[serde(flatten)]
    fields: Credentials,
    info: Option<Credentials>,
}

fn issued_key(
    resource: SensitiveResource,
    response: &ApiResp,
    existing_id: Option<&str>,
) -> Result<IssuedOpenApiKey, LarkError> {
    let data: Issuance = decode_response(resource, response)?
        .ok_or_else(|| invalid_response(resource, response, "missing key issuance data"))?;
    let info = data.info.unwrap_or_default();
    let nonblank = |s: &String| !s.trim().is_empty();
    let api_key_id = data
        .fields
        .api_key_id
        .filter(nonblank)
        .or_else(|| info.api_key_id.filter(nonblank))
        .or_else(|| existing_id.map(str::to_owned))
        .ok_or_else(|| invalid_response(resource, response, "missing key ID"))?;
    let api_key = info
        .api_key
        .filter(nonblank)
        .or_else(|| data.fields.api_key.filter(nonblank))
        .ok_or_else(|| invalid_response(resource, response, "missing issued key"))?;
    Ok(IssuedOpenApiKey {
        api_key_id,
        api_key,
    })
}

impl OpenApiKeyResource<'_> {
    /// Issue a key once with a user token and `spark:app:write`. Store its secret securely.
    pub async fn create(
        &self,
        request: &CreateOpenApiKeyRequest<'_>,
        option: &RequestOption,
    ) -> Result<IssuedOpenApiKey, LarkError> {
        validate_user_json(self.config, option)?;
        request.body.validate()?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/oapi_apikeys",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", request.app_id)?)
        .json_body(&request.body)?
        .without_replay()
        .send_raw()
        .await?;
        issued_key(SensitiveResource::OpenApiKeyList, &response, None)
    }

    /// Rotate a key once with a user token and `spark:app:write`.
    /// The previous secret stops working immediately. The key keeps its configuration.
    pub async fn reset(
        &self,
        app_id: &str,
        key_id: &str,
        option: &RequestOption,
    ) -> Result<IssuedOpenApiKey, LarkError> {
        validate_user_json(self.config, option)?;
        let key_id = required_segment("key_id", key_id)?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/oapi_apikeys/:key_id/refresh",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .path_param("key_id", key_id)
        .without_replay()
        .send_raw()
        .await?;
        issued_key(
            SensitiveResource::OpenApiKeyRefresh,
            &response,
            Some(key_id),
        )
    }

    /// Update the name or configuration once with a user token and `spark:app:write`.
    /// Only the supplied fields are sent. Returns masked metadata.
    pub async fn update(
        &self,
        request: &UpdateOpenApiKeyRequest<'_>,
        option: &RequestOption,
    ) -> Result<OpenApiKeyInfo, LarkError> {
        request.body.validate()?;
        self.patch(request.app_id, request.key_id, &request.body, option)
            .await
    }

    /// Enable a key once with a user token and `spark:app:write`. Returns masked metadata.
    pub async fn enable(
        &self,
        app_id: &str,
        key_id: &str,
        option: &RequestOption,
    ) -> Result<OpenApiKeyInfo, LarkError> {
        self.patch(app_id, key_id, &serde_json::json!({"status": 1}), option)
            .await
    }

    /// Disable a key once with a user token and `spark:app:write`. Returns masked metadata.
    pub async fn disable(
        &self,
        app_id: &str,
        key_id: &str,
        option: &RequestOption,
    ) -> Result<OpenApiKeyInfo, LarkError> {
        self.patch(app_id, key_id, &serde_json::json!({"status": 0}), option)
            .await
    }

    async fn patch(
        &self,
        app_id: &str,
        key_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<OpenApiKeyInfo, LarkError> {
        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/spark/v1/apps/:app_id/oapi_apikeys/:key_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .path_param("key_id", required_segment("key_id", key_id)?)
        .json_body(body)?
        .without_replay()
        .send_raw()
        .await?;
        key_metadata(&response)
    }

    /// Permanently delete a key once with a user token and `spark:app:write`.
    /// Use [Self::disable] for reversible revocation.
    pub async fn delete(
        &self,
        app_id: &str,
        key_id: &str,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        validate_user_json(self.config, option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/spark/v1/apps/:app_id/oapi_apikeys/:key_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", required_segment("app_id", app_id)?)
        .path_param("key_id", required_segment("key_id", key_id)?)
        .without_replay()
        .send_raw()
        .await?;
        decode_response::<serde::de::IgnoredAny>(SensitiveResource::OpenApiKey, &response)?;
        Ok(())
    }
}
