//! Single-attempt role and membership writes.

use serde::Serialize;
use serde_json::{Map, Value};

use super::{
    RoleFields, RoleMembers, RoleResource, app_id, decode_response, invalid_response, member_ids,
    object, role_id, valid_id,
};
use crate::JsonValue;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{RestRequest, validate_user_json};
use crate::transport::SensitiveResource::{
    self, SparkRoleAdd, SparkRoleDetail, SparkRoleList, SparkRoleRemove,
};

/// Fields for a new application role.
#[must_use]
#[derive(Debug, Clone, Copy, Serialize)]
pub struct CreateRole<'a> {
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    role_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<&'a str>,
}

impl<'a> CreateRole<'a> {
    /// Create a named role with a server-assigned ID by default.
    pub fn new(name: &'a str) -> Self {
        Self {
            name: name.trim(),
            role_id: None,
            description: None,
        }
    }

    /// Supply 1–64 ASCII letters, digits, underscores or hyphens.
    pub fn role_id(mut self, id: &'a str) -> Self {
        self.role_id = Some(id.trim());
        self
    }

    /// Set a description, including an explicitly empty string.
    pub fn description(mut self, description: &'a str) -> Self {
        self.description = Some(description.trim());
        self
    }
}

/// Changes to a role. Omitted fields stay unchanged.
#[must_use]
#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct UpdateRole<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<&'a str>,
}

impl<'a> UpdateRole<'a> {
    /// Supply at least one change before calling [`RoleResource::update`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Set a nonblank role name.
    pub fn name(mut self, name: &'a str) -> Self {
        self.name = Some(name.trim());
        self
    }

    /// Set a description. Pass an empty string to clear it.
    pub fn description(mut self, description: &'a str) -> Self {
        self.description = Some(description.trim());
        self
    }
}

/// One batch of 1–100 members across all three groups.
#[must_use]
#[derive(Debug, Default, Clone, Copy, Serialize)]
pub struct RoleMemberBatch<'a> {
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    users: &'a [&'a str],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    departments: &'a [&'a str],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    chats: &'a [&'a str],
}

impl<'a> RoleMemberBatch<'a> {
    /// Start a batch. Empty batches are rejected before sending.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the user open IDs (`ou_`).
    pub fn users(mut self, ids: &'a [&'a str]) -> Self {
        self.users = ids;
        self
    }

    /// Set the open department IDs (`od-`).
    pub fn departments(mut self, ids: &'a [&'a str]) -> Self {
        self.departments = ids;
        self
    }

    /// Set the open chat IDs (`oc_`).
    pub fn chats(mut self, ids: &'a [&'a str]) -> Self {
        self.chats = ids;
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        let total = self.users.len() + self.departments.len() + self.chats.len();
        if !(1..=100).contains(&total) {
            return Err(LarkError::IllegalParam(
                "expected 1 to 100 role members".into(),
            ));
        }
        for (ids, prefix) in [
            (self.users, "ou_"),
            (self.departments, "od-"),
            (self.chats, "oc_"),
        ] {
            if ids
                .iter()
                .any(|id| !valid_id(id, prefix) || id.contains(','))
            {
                return Err(LarkError::IllegalParam("invalid role member ID".into()));
            }
        }
        Ok(())
    }
}

/// Scope of a membership removal. Clearing the role requires an explicit choice.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum RemoveRoleMembers<'a> {
    /// Remove only the named members.
    Selected(RoleMemberBatch<'a>),
    /// Remove every user, department and chat. The role itself remains.
    All,
}

/// A creation or update acknowledgement. Spark may return only a role ID.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RoleWriteResult {
    /// ID assigned or confirmed by Spark.
    pub role_id: String,
    /// Name when returned by Spark.
    pub name: Option<String>,
    /// Description when returned by Spark.
    pub description: Option<String>,
    /// Membership count when returned by Spark.
    pub member_count: Option<u64>,
    /// Additional response fields, including any extra fields under `role`.
    pub metadata: JsonValue,
}

/// Acknowledgement of a role deletion.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RoleDeletion {
    /// The requested ID, verified against the response when present.
    pub role_id: String,
    /// Original data object, including any audit ID. Spark can return `{}`.
    pub data: JsonValue,
}

/// Membership fields supplied by Spark after a write.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RoleMemberChange {
    /// Only groups present in the acknowledgement. Omitted groups remain unknown.
    pub members: RoleMembers,
    /// Other response fields, such as `audit_id`, `status` or `removed`.
    pub metadata: JsonValue,
}

impl RoleResource<'_> {
    /// Create a role once with a user token and `spark:app:write`.
    pub async fn create(
        &self,
        app: &str,
        body: &CreateRole<'_>,
        option: &RequestOption,
    ) -> Result<RoleWriteResult, LarkError> {
        validate_user_json(self.config, option)?;
        if body.name.is_empty() {
            return Err(LarkError::IllegalParam("role name is required".into()));
        }
        let expected = body.role_id.map(role_id).transpose()?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/roles",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id(app)?)
        .json_body(body)?
        .without_replay()
        .send_raw()
        .await?;
        acknowledgement(SparkRoleList, &response, expected)
    }

    /// Patch supplied fields once with a user token and `spark:app:write`.
    pub async fn update(
        &self,
        app: &str,
        role: &str,
        body: &UpdateRole<'_>,
        option: &RequestOption,
    ) -> Result<RoleWriteResult, LarkError> {
        validate_user_json(self.config, option)?;
        let role = role_id(role)?;
        if body.name == Some("") || (body.name.is_none() && body.description.is_none()) {
            return Err(LarkError::IllegalParam(
                "provide a nonblank role name or a description".into(),
            ));
        }
        let response = RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/spark/v1/apps/:app_id/roles/:role_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id(app)?)
        .path_param("role_id", role)
        .json_body(body)?
        .without_replay()
        .send_raw()
        .await?;
        acknowledgement(SparkRoleDetail, &response, Some(role))
    }

    /// Permanently delete the role once with a user token and `spark:app:write`.
    /// Confirm the role and its membership before calling this method.
    pub async fn delete(
        &self,
        app: &str,
        role: &str,
        option: &RequestOption,
    ) -> Result<RoleDeletion, LarkError> {
        validate_user_json(self.config, option)?;
        let role = role_id(role)?;
        let response = RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/spark/v1/apps/:app_id/roles/:role_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id(app)?)
        .path_param("role_id", role)
        .without_replay()
        .send_raw()
        .await?;
        let data = object(SparkRoleDetail, &response)?;
        if !data.is_empty()
            && (data.get("role_id").and_then(Value::as_str) != Some(role)
                || data.get("deleted").and_then(Value::as_bool) != Some(true))
        {
            return Err(invalid_response(
                SparkRoleDetail,
                &response,
                "invalid role deletion acknowledgement",
            ));
        }
        Ok(RoleDeletion {
            role_id: role.to_owned(),
            data: Value::Object(data).into(),
        })
    }

    /// Add one batch once with a user token and `spark:app:write`.
    /// No response data yields `None` even if the request succeeded.
    pub async fn add_members(
        &self,
        app: &str,
        role: &str,
        batch: &RoleMemberBatch<'_>,
        option: &RequestOption,
    ) -> Result<Option<RoleMemberChange>, LarkError> {
        validate_user_json(self.config, option)?;
        batch.validate()?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/roles/:role_id/member_add",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id(app)?)
        .path_param("role_id", role_id(role)?)
        .json_body(batch)?
        .without_replay()
        .send_raw()
        .await?;
        member_change(SparkRoleAdd, &response)
    }

    /// Remove selected members or explicitly clear all groups once with a
    /// user token and `spark:app:write`. No response data yields `None`.
    pub async fn remove_members(
        &self,
        app: &str,
        role: &str,
        removal: RemoveRoleMembers<'_>,
        option: &RequestOption,
    ) -> Result<Option<RoleMemberChange>, LarkError> {
        validate_user_json(self.config, option)?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/roles/:role_id/member_remove",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id(app)?)
        .path_param("role_id", role_id(role)?);
        let request = match removal {
            RemoveRoleMembers::Selected(batch) => {
                batch.validate()?;
                request.json_body(&batch)?
            }
            RemoveRoleMembers::All => request.json_body(&serde_json::json!({"all": true}))?,
        };
        let response = request.without_replay().send_raw().await?;
        member_change(SparkRoleRemove, &response)
    }
}

fn acknowledgement(
    resource: SensitiveResource,
    response: &ApiResp,
    expected: Option<&str>,
) -> Result<RoleWriteResult, LarkError> {
    let invalid = || {
        invalid_response(
            resource,
            response,
            "invalid or mismatched role acknowledgement",
        )
    };
    let mut data = object(resource, response)?;
    let fields = data
        .get_mut("role")
        .and_then(Value::as_object_mut)
        .ok_or_else(invalid)?;
    let result = RoleFields::parse(fields).ok_or_else(invalid)?;
    if expected.is_some_and(|id| id != result.role_id) {
        return Err(invalid());
    }
    if fields.is_empty() {
        data.remove("role");
    }
    Ok(RoleWriteResult {
        role_id: result.role_id,
        name: result.name,
        description: result.description,
        member_count: result.member_count,
        metadata: Value::Object(data).into(),
    })
}

fn member_change(
    resource: SensitiveResource,
    response: &ApiResp,
) -> Result<Option<RoleMemberChange>, LarkError> {
    let Some(mut data) = decode_response::<Map<String, Value>>(resource, response)? else {
        return Ok(None);
    };
    let mut group = |key: &str, prefix: &str| match data.remove(key) {
        None => Ok(None),
        Some(value) => member_ids(value, prefix)
            .map(Some)
            .ok_or_else(|| invalid_response(resource, response, "invalid role member group")),
    };
    let members = RoleMembers {
        users: group("users", "ou_")?,
        departments: group("departments", "od-")?,
        chats: group("chats", "oc_")?,
    };
    Ok(Some(RoleMemberChange {
        members,
        metadata: Value::Object(data).into(),
    }))
}
