//! Manage Spark app roles independently of the app's direct collaborators.

use serde::Serialize;
use serde_json::{Map, Value};

use super::sensitive_response::decode_response;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{RestRequest, validate_user_json};
use crate::transport::SensitiveResource::{
    self, SparkRoleDetail, SparkRoleList, SparkRoleMembers, SparkUserRoles,
};

mod writes;
pub use writes::{
    CreateRole, RemoveRoleMembers, RoleDeletion, RoleMemberBatch, RoleMemberChange,
    RoleWriteResult, UpdateRole,
};

/// One server page of application roles.
#[must_use]
#[derive(Debug, Clone, Copy)]
pub struct ListRolesQuery<'a> {
    app_id: &'a str,
    limit: u32,
    offset: u64,
    name: Option<&'a str>,
}

impl<'a> ListRolesQuery<'a> {
    /// Start at offset zero with a limit of 20.
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            limit: 20,
            offset: 0,
            name: None,
        }
    }

    /// Request 1 to 100 roles.
    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = limit;
        self
    }

    /// Resume at a zero-based server offset.
    pub fn offset(mut self, offset: u64) -> Self {
        self.offset = offset;
        self
    }

    /// Pass a name hint to Spark. Some servers ignore it. Check returned names
    /// and all pages before resolving a role by name.
    pub fn name(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }
}

/// A Spark application role.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SparkRole {
    /// Identifier scoped to the application.
    pub role_id: String,
    /// Role name.
    pub name: String,
    /// Description when supplied, including an explicitly empty string.
    pub description: Option<String>,
    /// Membership count when supplied by Spark.
    pub member_count: Option<u64>,
}

/// A single page in server order.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SparkRolePage {
    /// Roles on this page.
    pub items: Vec<SparkRole>,
    /// Total reported by Spark.
    pub total: u64,
    /// Whether the server reports more results.
    pub has_more: bool,
    /// Requested offset plus limit when more results are available.
    pub next_offset: Option<u64>,
}

/// Which member groups to request from Spark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RoleMemberFilter {
    /// Request all three groups.
    All,
    /// Only user open IDs.
    User,
    /// Only open department IDs.
    Department,
    /// Only chat IDs. Return any filter rejection to the caller.
    Chat,
    /// On a known chat filter rejection, allow one additional unfiltered
    /// lookup and retain only the chat IDs.
    ChatWithFallback,
}

impl RoleMemberFilter {
    fn as_str(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::User => Some("user"),
            Self::Department => Some("department"),
            Self::Chat | Self::ChatWithFallback => Some("chat"),
        }
    }
}

/// A requested empty group is `Some(vec![])`. Unrequested groups are `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RoleMembers {
    /// User open IDs.
    pub users: Option<Vec<String>>,
    /// Open department IDs.
    pub departments: Option<Vec<String>>,
    /// Open chat IDs.
    pub chats: Option<Vec<String>>,
}

/// Manage Spark app roles with a user access token. Reads require
/// `spark:app:read` and writes require `spark:app:write`.
pub struct RoleResource<'a> {
    pub(super) config: &'a Config,
}

impl RoleResource<'_> {
    /// Fetch one page without following offsets or resolving names locally.
    pub async fn list(
        &self,
        query: &ListRolesQuery<'_>,
        option: &RequestOption,
    ) -> Result<SparkRolePage, LarkError> {
        validate_user_json(self.config, option)?;
        let app = app_id(query.app_id)?;
        let name = query.name.map(str::trim);
        if !(1..=100).contains(&query.limit) || name == Some("") {
            return Err(LarkError::out_of_range(
                "limit",
                "expected limit 1..=100 and a nonblank role name if supplied",
            ));
        }
        let next = query
            .offset
            .checked_add(u64::from(query.limit))
            .ok_or_else(|| LarkError::out_of_range("offset", "role offset overflow"))?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/roles",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app)
        .query("limit", query.limit)
        .query("offset", query.offset)
        .query("name", name)
        .send_raw()
        .await?;
        let mut data = object(SparkRoleList, &response)?;
        let invalid = || response.invalid_field("data", crate::ResponseFieldFailure::Invalid);
        let has_more = data
            .get("has_more")
            .and_then(Value::as_bool)
            .ok_or_else(invalid)?;
        Ok(SparkRolePage {
            items: roles(data.remove("items")).ok_or_else(invalid)?,
            total: data.get("total").and_then(count).ok_or_else(invalid)?,
            has_more,
            next_offset: has_more.then_some(next),
        })
    }

    /// Get one role by ID and verify the returned role belongs to the request.
    pub async fn get(
        &self,
        app: &str,
        role: &str,
        option: &RequestOption,
    ) -> Result<SparkRole, LarkError> {
        validate_user_json(self.config, option)?;
        let role = role_id(role)?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/roles/:role_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id(app)?)
        .path_param("role_id", role)
        .send_raw()
        .await?;
        object(SparkRoleDetail, &response)?
            .remove("role")
            .and_then(parse_role)
            .filter(|item| item.role_id == role)
            .ok_or_else(|| {
                response.invalid_field("data.role", crate::ResponseFieldFailure::Invalid)
            })
    }

    /// List role members. Only [`RoleMemberFilter::ChatWithFallback`] allows
    /// broadening a rejected chat lookup to an unfiltered read.
    pub async fn list_members(
        &self,
        app: &str,
        role: &str,
        filter: RoleMemberFilter,
        option: &RequestOption,
    ) -> Result<RoleMembers, LarkError> {
        validate_user_json(self.config, option)?;
        let app = app_id(app)?;
        let role = role_id(role)?;
        let request = |kind: RoleMemberFilter| {
            RestRequest::new(
                self.config,
                http::Method::GET,
                "/open-apis/spark/v1/apps/:app_id/roles/:role_id/member_list",
                vec![AccessTokenType::User],
                option,
            )
            .path_param("app_id", app)
            .path_param("role_id", role)
            .query("member_type", kind.as_str())
            .send_raw()
        };
        let response = request(filter).await?;
        match object(SparkRoleMembers, &response) {
            Err(LarkError::Api(err))
                if filter == RoleMemberFilter::ChatWithFallback
                    && unsupported_chat_filter(err.code, &response) =>
            {
                let fallback = request(RoleMemberFilter::All).await?;
                object(SparkRoleMembers, &fallback)
                    .and_then(|data| members(data, filter, &fallback))
            }
            other => other.and_then(|data| members(data, filter, &response)),
        }
    }

    /// Look up roles matching a user open ID. This read uses POST and
    /// does not enumerate roles or their members.
    pub async fn list_for_user(
        &self,
        app: &str,
        user_open_id: &str,
        option: &RequestOption,
    ) -> Result<Vec<SparkRole>, LarkError> {
        validate_user_json(self.config, option)?;
        #[derive(Serialize)]
        struct Body<'a> {
            target_user_id: &'a str,
        }
        let user = user_open_id.trim();
        if !valid_id(user, "ou_") {
            return Err(LarkError::invalid("open_id", "expected a user open ID"));
        }
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/user_role_list",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id(app)?)
        .json_body(&Body {
            target_user_id: user,
        })?
        .send_raw()
        .await?;
        roles(object(SparkUserRoles, &response)?.remove("roles")).ok_or_else(|| {
            response.invalid_field("data.roles", crate::ResponseFieldFailure::Invalid)
        })
    }
}

fn valid_id(value: &str, prefix: &str) -> bool {
    value.starts_with(prefix)
        && value.len() > prefix.len()
        && !value
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "/\\?#%".contains(c))
}

fn app_id(value: &str) -> Result<&str, LarkError> {
    let value = value.trim();
    if !valid_id(value, "app_") {
        return Err(LarkError::invalid("app_id", "expected a Spark app ID"));
    }
    Ok(value)
}

fn role_id(value: &str) -> Result<&str, LarkError> {
    let value = value.trim();
    if !(1..=64).contains(&value.len())
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(LarkError::invalid("role_id", "invalid Spark role ID"));
    }
    Ok(value)
}

fn object(
    resource: SensitiveResource,
    response: &ApiResp,
) -> Result<Map<String, Value>, LarkError> {
    decode_response(resource, response)?.ok_or_else(|| response.missing_field("data"))
}

fn count(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        let text = value.as_str()?;
        text.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| text.parse().ok())
            .flatten()
    })
}

fn roles(items: Option<Value>) -> Option<Vec<SparkRole>> {
    let Value::Array(items) = items? else {
        return None;
    };
    items.into_iter().map(parse_role).collect()
}

// Writes may acknowledge only an ID. Read responses also require a name.
struct RoleFields {
    role_id: String,
    name: Option<String>,
    description: Option<String>,
    member_count: Option<u64>,
}

impl RoleFields {
    fn parse(fields: &mut Map<String, Value>) -> Option<Self> {
        let Value::String(role_id) = fields.remove("role_id")? else {
            return None;
        };
        if role_id.trim().is_empty() {
            return None;
        }
        let name = match fields.remove("name") {
            Some(Value::String(name)) if !name.trim().is_empty() => Some(name),
            None => None,
            _ => return None,
        };
        let description = match fields.remove("description") {
            Some(Value::String(text)) => Some(text),
            None => None,
            _ => return None,
        };
        let member_count = match fields.remove("member_count") {
            Some(value) => Some(count(&value)?),
            None => None,
        };
        Some(Self {
            role_id,
            name,
            description,
            member_count,
        })
    }
}

fn parse_role(mut value: Value) -> Option<SparkRole> {
    let role = RoleFields::parse(value.as_object_mut()?)?;
    Some(SparkRole {
        role_id: role.role_id,
        name: role.name?,
        description: role.description,
        member_count: role.member_count,
    })
}

fn unsupported_chat_filter(code: i64, response: &ApiResp) -> bool {
    if !matches!(response.status_code, 200..=299 | 400) {
        return false;
    }
    if matches!(code, 3344040 | 400004040) {
        return true;
    }
    // Some legacy servers use code 2 for unrelated parameters. The read-only
    // compatibility fallback requires the specific field name. Keep both
    // untrusted messages local to this check, outside the returned error.
    #[derive(serde::Deserialize)]
    struct LegacyDiagnostic {
        msg: Option<String>,
        error: Option<LegacyDetail>,
    }
    #[derive(serde::Deserialize)]
    struct LegacyDetail {
        message: Option<String>,
    }
    code == 2
        && serde_json::from_slice::<LegacyDiagnostic>(&response.raw_body).is_ok_and(|diagnostic| {
            diagnostic
                .error
                .and_then(|detail| detail.message)
                .filter(|message| !message.is_empty())
                .or(diagnostic.msg)
                .is_some_and(|message| message.to_ascii_lowercase().contains("member_type"))
        })
}

fn members(
    mut data: Map<String, Value>,
    filter: RoleMemberFilter,
    response: &ApiResp,
) -> Result<RoleMembers, LarkError> {
    // Only an exact empty object is the service's empty membership sentinel.
    let empty = data.is_empty();
    let mut group = |kind, key: &str, prefix: &str| -> Result<Option<Vec<String>>, LarkError> {
        if filter != RoleMemberFilter::All && filter.as_str() != Some(kind) {
            return Ok(None);
        }
        if empty {
            return Ok(Some(Vec::new()));
        }
        let invalid =
            || response.invalid_field("data.members", crate::ResponseFieldFailure::Invalid);
        let ids = data.remove(key).and_then(|value| member_ids(value, prefix));
        ids.map(Some).ok_or_else(invalid)
    };
    Ok(RoleMembers {
        users: group("user", "users", "ou_")?,
        departments: group("department", "departments", "od-")?,
        chats: group("chat", "chats", "oc_")?,
    })
}

fn member_ids(value: Value, prefix: &str) -> Option<Vec<String>> {
    let Value::Array(ids) = value else {
        return None;
    };
    ids.into_iter()
        .map(|id| match id {
            Value::String(id) if valid_id(&id, prefix) => Some(id),
            _ => None,
        })
        .collect()
}
