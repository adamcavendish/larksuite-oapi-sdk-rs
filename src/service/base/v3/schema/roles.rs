//! Base v3 advanced permissions and role configuration.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{V3, required, schema_request, with_app_id};
use crate::config::Config;
use crate::resp::RawResponse;
use crate::service::common::{EmptyResp, FromRawResponse, RestRequest};
use crate::transport::{EnvelopeMode, SensitiveResource};
use crate::{JsonValue, LarkError, RequestOption};

/// Role kinds that can be updated. Only custom roles can be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BaseRoleType {
    CustomRole,
    Reader,
    Editor,
}

/// The top-level rule maps are keyed by permission or resource name.
/// Omitted maps stay absent on a delta update.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BaseRoleRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_rule_map: Option<BTreeMap<String, bool>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table_rule_map: Option<BTreeMap<String, JsonValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dashboard_rule_map: Option<BTreeMap<String, JsonValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docx_rule_map: Option<BTreeMap<String, JsonValue>>,
}

/// A custom role definition or a delta for an existing role.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct BaseRoleConfig {
    pub role_name: String,
    pub role_type: BaseRoleType,
    #[serde(flatten)]
    pub rules: BaseRoleRules,
}

impl BaseRoleConfig {
    pub fn new(name: impl Into<String>, role_type: BaseRoleType) -> Self {
        Self {
            role_name: name.into(),
            role_type,
            rules: BaseRoleRules::default(),
        }
    }

    pub fn custom(name: impl Into<String>) -> Self {
        Self::new(name, BaseRoleType::CustomRole)
    }

    /// Set one Base-level permission. Explicit false values are sent.
    pub fn permission(mut self, name: impl Into<String>, enabled: bool) -> Self {
        self.rules
            .base_rule_map
            .get_or_insert_with(BTreeMap::new)
            .insert(name.into(), enabled);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        required("role name", &self.role_name)?;
        if let Some(map) = &self.rules.base_rule_map {
            for name in map.keys() {
                required("permission name", name)?;
            }
        }
        for rules in [
            &self.rules.table_rule_map,
            &self.rules.dashboard_rule_map,
            &self.rules.docx_rule_map,
        ]
        .into_iter()
        .flatten()
        {
            for (name, rule) in rules {
                required("resource name", name)?;
                if !rule.is_object() {
                    return Err(LarkError::invalid(
                        "resource_rule",
                        "a resource rule must be an object",
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Role summaries can omit the permission maps exposed by the detail endpoint.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BaseRole {
    pub role_id: Option<String>,
    pub role_name: Option<String>,
    pub role_type: Option<String>,
    #[serde(flatten)]
    pub rules: BaseRoleRules,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

impl_resp!(ListBaseRolesResp, Vec<BaseRole>);
impl_resp!(GetBaseRoleResp, BaseRole);
impl_resp!(CreateBaseRoleResp, BaseRole);
impl_resp!(UpdateBaseRoleResp, BaseRole);
pub type DeleteBaseRoleResp = EmptyResp;
pub type SetAdvancedPermissionsResp = EmptyResp;

/// The service may encode both the business envelope and its data as JSON strings.
fn unpack(value: Value) -> Result<Value, LarkError> {
    match value {
        Value::String(s) if s.is_empty() => Ok(Value::Null),
        Value::String(s) => serde_json::from_str(&s).map_err(LarkError::json_decode),
        other => Ok(other),
    }
}

async fn role_response<T: DeserializeOwned, R: FromRawResponse<T>>(
    request: RestRequest<'_>,
    mode: EnvelopeMode,
) -> Result<R, LarkError> {
    // Even an operation returning EmptyResp can carry a nested rejection.
    let (response, raw) = request.send_envelope::<Value>(mode).await?;
    let invalid = || response.invalid_field("data", crate::ResponseFieldFailure::Invalid);
    let mut data = unpack(raw.data.unwrap_or_default()).map_err(|_| invalid())?;
    if let Some(code) = data.get("code") {
        let code = code.as_i64().ok_or_else(invalid)?;
        if code != 0 {
            let log_id = data.pointer("/error/log_id").and_then(Value::as_str);
            let resource =
                SensitiveResource::BaseSchema("/open-apis/base/v3/bases/:base_token/roles");
            return Err(resource.rejection(&response, code, log_id).into());
        }
        let inner = data.get_mut("data").map(Value::take).unwrap_or_default();
        data = unpack(inner).map_err(|_| invalid())?;
    }
    let data = serde_json::from_value::<Option<T>>(data).map_err(|_| invalid())?;
    Ok(R::from_raw_response(
        response,
        RawResponse {
            code_error: raw.code_error,
            data,
        },
    ))
}

pub struct BaseRoleResource<'a> {
    config: &'a Config,
}

impl<'a> V3<'a> {
    /// Access document roles. Calls never turn on advanced permissions implicitly.
    pub fn role(&self) -> BaseRoleResource<'a> {
        BaseRoleResource {
            config: self.view.config,
        }
    }

    /// Enable or disable advanced permissions with `base:app:update`.
    /// Disabling advanced permissions invalidates existing custom roles.
    pub async fn set_advanced_permissions(
        &self,
        base_token: &str,
        enabled: bool,
        option: &RequestOption,
    ) -> Result<SetAdvancedPermissionsResp, LarkError> {
        let option = with_app_id(self.view.config, option)?;
        let req = schema_request(
            self.view.config,
            http::Method::PUT,
            "/open-apis/base/v3/bases/:base_token/advperm/enable",
            &[("base_token", base_token)],
            &option,
        )?
        .without_replay()
        .query("enable", enabled);
        role_response::<Value, _>(req, EnvelopeMode::AllowEmpty).await
    }
}

impl BaseRoleResource<'_> {
    /// Fetch the role summaries for a Base with `base:role:read`.
    pub async fn list(
        &self,
        base_token: &str,
        option: &RequestOption,
    ) -> Result<ListBaseRolesResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        let req = schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/roles",
            &[("base_token", base_token)],
            &option,
        )?;
        role_response::<Vec<BaseRole>, _>(req, EnvelopeMode::Required).await
    }

    /// Fetch one role and its configuration with `base:role:read`.
    pub async fn get(
        &self,
        base_token: &str,
        role_id: &str,
        option: &RequestOption,
    ) -> Result<GetBaseRoleResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        let req = schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/roles/:role_id",
            &[("base_token", base_token), ("role_id", role_id)],
            &option,
        )?;
        role_response::<BaseRole, _>(req, EnvelopeMode::Required).await
    }

    /// Create a custom role with `base:role:create`.
    pub async fn create(
        &self,
        base_token: &str,
        body: &BaseRoleConfig,
        option: &RequestOption,
    ) -> Result<CreateBaseRoleResp, LarkError> {
        if body.role_type != BaseRoleType::CustomRole {
            return Err(LarkError::unsupported(
                "role",
                "only custom roles can be created",
            ));
        }
        body.validate()?;
        let option = with_app_id(self.config, option)?;
        let req = schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/roles",
            &[("base_token", base_token)],
            &option,
        )?
        .without_replay()
        .json_body(body)?;
        role_response::<BaseRole, _>(req, EnvelopeMode::Required).await
    }

    /// Merge the supplied permission changes with `base:role:update`.
    /// Include the current role name and type alongside the intended changes.
    pub async fn update(
        &self,
        base_token: &str,
        role_id: &str,
        body: &BaseRoleConfig,
        option: &RequestOption,
    ) -> Result<UpdateBaseRoleResp, LarkError> {
        body.validate()?;
        let option = with_app_id(self.config, option)?;
        let req = schema_request(
            self.config,
            http::Method::PUT,
            "/open-apis/base/v3/bases/:base_token/roles/:role_id",
            &[("base_token", base_token), ("role_id", role_id)],
            &option,
        )?
        .without_replay()
        .json_body(body)?;
        role_response::<BaseRole, _>(req, EnvelopeMode::Required).await
    }

    /// Delete a custom role with `base:role:delete`.
    pub async fn delete(
        &self,
        base_token: &str,
        role_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteBaseRoleResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        let req = schema_request(
            self.config,
            http::Method::DELETE,
            "/open-apis/base/v3/bases/:base_token/roles/:role_id",
            &[("base_token", base_token), ("role_id", role_id)],
            &option,
        )?
        .without_replay();
        role_response::<Value, _>(req, EnvelopeMode::AllowEmpty).await
    }
}
