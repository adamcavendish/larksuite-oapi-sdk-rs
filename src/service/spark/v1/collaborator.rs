use serde::{Deserialize, Serialize};

use super::require_app_user;
use super::sensitive_response::{decode_response, invalid_response, required_segment};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::RestRequest;
use crate::transport::SensitiveResource;

const RESOURCE: SensitiveResource = SensitiveResource::Collaborator;

/// Permission granted to a direct collaborator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CollaboratorRole {
    View,
    Edit,
    FullAccess,
}

impl CollaboratorRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::Edit => "edit",
            Self::FullAccess => "full_access",
        }
    }
}

/// Kind of collaborator to include in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CollaboratorType {
    User,
    Department,
    Chat,
}

impl CollaboratorType {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Department => "department",
            Self::Chat => "chat",
        }
    }
}

/// Optional filters for an app's unpaginated list of direct collaborators.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListCollaboratorsQuery<'a> {
    pub app_id: &'a str,
    pub role: Option<CollaboratorRole>,
    pub member_type: Option<CollaboratorType>,
}

impl<'a> ListCollaboratorsQuery<'a> {
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            role: None,
            member_type: None,
        }
    }

    pub fn role(mut self, value: impl Into<Option<CollaboratorRole>>) -> Self {
        self.role = value.into();
        self
    }

    pub fn member_type(mut self, value: impl Into<Option<CollaboratorType>>) -> Self {
        self.member_type = value.into();
        self
    }
}

/// The external ID of the user, department, or chat that holds the permission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "member_type", content = "member_id", rename_all = "snake_case")]
#[non_exhaustive]
pub enum CollaboratorIdentity {
    User(String),
    Department(String),
    Chat(String),
}

/// A direct collaborator on a Spark app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct Collaborator {
    #[serde(flatten)]
    pub identity: CollaboratorIdentity,
    pub name: Option<String>,
    pub role: CollaboratorRole,
}

/// Policy fields reported by Spark for a particular app.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct CollaboratorSettings {
    pub external_access: Option<String>,
    pub external_invite: Option<String>,
    pub link_share: Option<String>,
    pub manage_collaborators_by: Option<String>,
    pub comment_by: Option<String>,
    pub copy_download_by: Option<String>,
}

impl CollaboratorSettings {
    fn values_are_valid(&self) -> bool {
        use CollaboratorSettingField::*;
        [
            (ExternalAccess, self.external_access.as_deref()),
            (ExternalInvite, self.external_invite.as_deref()),
            (LinkShare, self.link_share.as_deref()),
            (
                ManageCollaboratorsBy,
                self.manage_collaborators_by.as_deref(),
            ),
            (CommentBy, self.comment_by.as_deref()),
            (CopyDownloadBy, self.copy_download_by.as_deref()),
        ]
        .into_iter()
        .all(|(field, value)| field.allows(value))
    }
}

/// Whether external access is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CollaboratorExternalAccess {
    Enabled,
    Disabled,
}

/// Who can access the app through a shared link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum CollaboratorLinkShare {
    Closed,
    TenantReadable,
    TenantEditable,
    AnyoneReadable,
}

/// Who can manage the app's collaborators.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum CollaboratorManageBy {
    Anyone,
    SameTenant,
    FullAccess,
}

/// Who can comment on the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CollaboratorCommentBy {
    Viewer,
    Editor,
}

/// Partial update of the writable policy fields. Set at least one field.
/// External invitations follow external access, and copy/download policy is read-only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CollaboratorSettingsPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_access: Option<CollaboratorExternalAccess>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link_share: Option<CollaboratorLinkShare>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manage_collaborators_by: Option<CollaboratorManageBy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment_by: Option<CollaboratorCommentBy>,
}

/// Result of adding or removing a direct collaborator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CollaboratorMutation {
    pub member: Collaborator,
    pub changed: bool,
}

/// Result of updating a direct collaborator's role.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub struct CollaboratorRoleUpdate {
    pub member: Collaborator,
    pub before_role: CollaboratorRole,
    pub after_role: CollaboratorRole,
    pub changed: bool,
}

/// Policy field reported in a settings change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CollaboratorSettingField {
    ExternalAccess,
    ExternalInvite,
    LinkShare,
    ManageCollaboratorsBy,
    CommentBy,
    CopyDownloadBy,
}

impl CollaboratorSettingField {
    fn allows(self, value: Option<&str>) -> bool {
        let allowed: &[&str] = match self {
            Self::ExternalAccess | Self::ExternalInvite => &["enabled", "disabled"],
            Self::LinkShare => &[
                "closed",
                "tenant-readable",
                "tenant-editable",
                "anyone-readable",
            ],
            Self::ManageCollaboratorsBy => &["anyone", "same-tenant", "full-access"],
            Self::CommentBy => &["viewer", "editor"],
            Self::CopyDownloadBy => &["viewer", "editor", "full-access"],
        };
        value.is_none_or(|value| allowed.contains(&value))
    }
}

/// Before and after values for one policy field.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct CollaboratorSettingChange {
    pub field: CollaboratorSettingField,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// Result of applying a partial collaborator policy update.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[non_exhaustive]
pub struct CollaboratorSettingsUpdate {
    pub settings: CollaboratorSettings,
    pub changes: Vec<CollaboratorSettingChange>,
    #[serde(default)]
    pub changed: bool,
}

/// Read and manage application collaborators and their policy.
pub struct CollaboratorResource<'a> {
    pub(super) config: &'a Config,
}

impl CollaboratorResource<'_> {
    /// List direct collaborators with a user token and the `spark:app:read` scope.
    pub async fn list(
        &self,
        query: &ListCollaboratorsQuery<'_>,
        option: &RequestOption,
    ) -> Result<Vec<Collaborator>, LarkError> {
        require_app_user(option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/members",
            vec![AccessTokenType::User],
            option,
        )
        .sensitive(RESOURCE)
        .path_param("app_id", required_segment("app_id", query.app_id)?)
        .query("role", query.role.map(CollaboratorRole::as_str))
        .query(
            "member_type",
            query.member_type.map(CollaboratorType::as_str),
        )
        .send_raw()
        .await?;

        let data: Option<ListData> = decode_response(RESOURCE, &response)?;
        let items = data
            .and_then(|data| data.items)
            .ok_or_else(|| invalid_response(RESOURCE, &response, "missing data.items"))?;
        items
            .into_iter()
            .map(|item| item.project(&response))
            .collect()
    }

    /// Get collaborator policy with a user token and the `spark:app:read` scope.
    pub async fn get_settings(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<CollaboratorSettings, LarkError> {
        require_app_user(option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/member-settings",
            vec![AccessTokenType::User],
            option,
        )
        .sensitive(RESOURCE)
        .path_param("app_id", required_segment("app_id", app_id)?)
        .send_raw()
        .await?;

        let data: Option<SettingsData> = decode_response(RESOURCE, &response)?;
        let settings = data
            .and_then(|data| data.settings)
            .ok_or_else(|| invalid_response(RESOURCE, &response, "missing data.settings"))?;
        if !settings.values_are_valid() {
            return Err(invalid_response(
                RESOURCE,
                &response,
                "invalid collaborator policy",
            ));
        }
        Ok(settings)
    }

    /// Add a collaborator with a user token and the `spark:app:write` scope.
    /// `None` leaves the notification behavior to Spark. If the outcome is
    /// unclear, call [Self::list] before attempting another write.
    pub async fn add(
        &self,
        app_id: &str,
        identity: &CollaboratorIdentity,
        role: CollaboratorRole,
        need_notification: Option<bool>,
        option: &RequestOption,
    ) -> Result<CollaboratorMutation, LarkError> {
        require_app_user(option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/members",
            vec![AccessTokenType::User],
            option,
        )
        .sensitive(RESOURCE)
        .path_param("app_id", require_write_app_id(app_id)?)
        .json_body(&MemberRoleBody {
            identity: WriteIdentity::try_from(identity)?,
            role,
            need_notification,
        })?
        .without_replay()
        .send_raw()
        .await?;
        decode_mutation(&response)
    }

    /// Change a collaborator's role with a user token and `spark:app:write`.
    /// If the outcome is unclear, call [Self::list] before attempting another write.
    pub async fn update(
        &self,
        app_id: &str,
        identity: &CollaboratorIdentity,
        role: CollaboratorRole,
        option: &RequestOption,
    ) -> Result<CollaboratorRoleUpdate, LarkError> {
        require_app_user(option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/spark/v1/apps/:app_id/members",
            vec![AccessTokenType::User],
            option,
        )
        .sensitive(RESOURCE)
        .path_param("app_id", require_write_app_id(app_id)?)
        .json_body(&MemberRoleBody {
            identity: WriteIdentity::try_from(identity)?,
            role,
            need_notification: None,
        })?
        .without_replay()
        .send_raw()
        .await?;

        let data: RoleUpdateData = decode_write_data(&response)?;
        Ok(CollaboratorRoleUpdate {
            member: data.member.project(&response)?,
            before_role: data.before_role,
            after_role: data.after_role,
            changed: data.changed,
        })
    }

    /// Remove a collaborator with a user token and the `spark:app:write` scope.
    /// If the outcome is unclear, call [Self::list] before attempting another write.
    pub async fn remove(
        &self,
        app_id: &str,
        identity: &CollaboratorIdentity,
        option: &RequestOption,
    ) -> Result<CollaboratorMutation, LarkError> {
        require_app_user(option)?;
        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/members/remove",
            vec![AccessTokenType::User],
            option,
        )
        .sensitive(RESOURCE)
        .path_param("app_id", require_write_app_id(app_id)?)
        .json_body(&WriteIdentity::try_from(identity)?)?
        .without_replay()
        .send_raw()
        .await?;
        decode_mutation(&response)
    }

    /// Update the selected policy fields with a user token and `spark:app:write`.
    /// If the outcome is unclear, call [Self::get_settings] before attempting another write.
    pub async fn update_settings(
        &self,
        app_id: &str,
        patch: &CollaboratorSettingsPatch,
        option: &RequestOption,
    ) -> Result<CollaboratorSettingsUpdate, LarkError> {
        require_app_user(option)?;
        if *patch == CollaboratorSettingsPatch::default() {
            return Err(LarkError::IllegalParam(
                "set at least one collaborator policy field".into(),
            ));
        }
        let response = RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/spark/v1/apps/:app_id/member-settings",
            vec![AccessTokenType::User],
            option,
        )
        .sensitive(RESOURCE)
        .path_param("app_id", require_write_app_id(app_id)?)
        .json_body(patch)?
        .without_replay()
        .send_raw()
        .await?;

        let data: CollaboratorSettingsUpdate = decode_write_data(&response)?;
        if !data.settings.values_are_valid()
            || !data.changes.iter().all(|change| {
                change.field.allows(change.before.as_deref())
                    && change.field.allows(change.after.as_deref())
            })
        {
            return Err(invalid_response(
                RESOURCE,
                &response,
                "invalid collaborator policy",
            ));
        }
        Ok(data)
    }
}

fn require_write_app_id(app_id: &str) -> Result<&str, LarkError> {
    let app_id = app_id.trim();
    valid_id(app_id, "app_").then_some(app_id).ok_or_else(|| {
        LarkError::IllegalParam("app_id must be a valid Spark app ID starting with app_".into())
    })
}

#[derive(Serialize)]
enum WriteIdentity<'a> {
    #[serde(rename = "user_open_id")]
    User(&'a str),
    #[serde(rename = "department_id")]
    Department(&'a str),
    #[serde(rename = "chat_id")]
    Chat(&'a str),
}

impl<'a> TryFrom<&'a CollaboratorIdentity> for WriteIdentity<'a> {
    type Error = LarkError;

    fn try_from(identity: &'a CollaboratorIdentity) -> Result<Self, Self::Error> {
        match identity {
            CollaboratorIdentity::User(id) if valid_id(id.trim(), "ou_") => {
                Ok(Self::User(id.trim()))
            }
            CollaboratorIdentity::Department(id) if valid_id(id.trim(), "od-") => {
                Ok(Self::Department(id.trim()))
            }
            CollaboratorIdentity::Chat(id) if valid_id(id.trim(), "oc_") => {
                Ok(Self::Chat(id.trim()))
            }
            _ => Err(LarkError::IllegalParam(
                "collaborator identity must contain a valid external ID for its type".into(),
            )),
        }
    }
}

#[derive(Serialize)]
struct MemberRoleBody<'a> {
    #[serde(flatten)]
    identity: WriteIdentity<'a>,
    role: CollaboratorRole,
    #[serde(skip_serializing_if = "Option::is_none")]
    need_notification: Option<bool>,
}

fn decode_write_data<T: serde::de::DeserializeOwned>(response: &ApiResp) -> Result<T, LarkError> {
    decode_response(RESOURCE, response)?
        .ok_or_else(|| invalid_response(RESOURCE, response, "missing data"))
}

fn decode_mutation(response: &ApiResp) -> Result<CollaboratorMutation, LarkError> {
    let data: MutationData = decode_write_data(response)?;
    Ok(CollaboratorMutation {
        member: data.member.project(response)?,
        changed: data.changed,
    })
}

#[derive(Deserialize)]
struct MutationData {
    member: WireCollaborator,
    #[serde(default)]
    changed: bool,
}

#[derive(Deserialize)]
struct RoleUpdateData {
    member: WireCollaborator,
    before_role: CollaboratorRole,
    after_role: CollaboratorRole,
    #[serde(default)]
    changed: bool,
}

#[derive(Deserialize)]
struct ListData {
    items: Option<Vec<WireCollaborator>>,
}

#[derive(Deserialize)]
struct SettingsData {
    settings: Option<CollaboratorSettings>,
}

#[derive(Deserialize)]
struct WireCollaborator {
    member_type: CollaboratorType,
    user_open_id: Option<String>,
    department_id: Option<String>,
    chat_id: Option<String>,
    name: Option<String>,
    role: CollaboratorRole,
}

impl WireCollaborator {
    fn project(self, response: &ApiResp) -> Result<Collaborator, LarkError> {
        self.into_collaborator()
            .ok_or_else(|| invalid_response(RESOURCE, response, "invalid collaborator identity"))
    }

    fn into_collaborator(self) -> Option<Collaborator> {
        let identity = match (
            self.member_type,
            self.user_open_id,
            self.department_id,
            self.chat_id,
        ) {
            (CollaboratorType::User, Some(id), None, None) if valid_id(&id, "ou_") => {
                CollaboratorIdentity::User(id)
            }
            (CollaboratorType::Department, None, Some(id), None) if valid_id(&id, "od-") => {
                CollaboratorIdentity::Department(id)
            }
            (CollaboratorType::Chat, None, None, Some(id)) if valid_id(&id, "oc_") => {
                CollaboratorIdentity::Chat(id)
            }
            _ => return None,
        };
        Some(Collaborator {
            identity,
            name: self.name,
            role: self.role,
        })
    }
}

fn valid_id(id: &str, prefix: &str) -> bool {
    id.starts_with(prefix)
        && id.len() > prefix.len()
        && !id.contains(|ch: char| ch.is_whitespace() || ch.is_control() || "?#%/\\".contains(ch))
}
