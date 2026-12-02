use serde::{Deserialize, Serialize};

use super::require_app_user;
use super::sensitive_response::{decode_response, invalid_response, required_segment};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::RestRequest;

const RESOURCE: &str = "Spark collaborator";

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
        [
            (
                self.external_access.as_deref(),
                &["enabled", "disabled"][..],
            ),
            (self.external_invite.as_deref(), &["enabled", "disabled"]),
            (
                self.link_share.as_deref(),
                &[
                    "closed",
                    "tenant-readable",
                    "tenant-editable",
                    "anyone-readable",
                ],
            ),
            (
                self.manage_collaborators_by.as_deref(),
                &["anyone", "same-tenant", "full-access"],
            ),
            (self.comment_by.as_deref(), &["viewer", "editor"]),
            (
                self.copy_download_by.as_deref(),
                &["viewer", "editor", "full-access"],
            ),
        ]
        .into_iter()
        .all(|(value, allowed)| value.is_none_or(|value| allowed.contains(&value)))
    }
}

/// Read application collaborators and their policy.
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
            .map(|item| {
                item.into_collaborator().ok_or_else(|| {
                    invalid_response(RESOURCE, &response, "invalid collaborator identity")
                })
            })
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
