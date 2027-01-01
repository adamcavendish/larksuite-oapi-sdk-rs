use super::ActorId;
use crate::{JsonValue, LarkError};

/// Get restricted mode white list bot.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct GetRestrictedModeWhiteListBot {
    /// Bot ID type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_id_type: Option<JsonValue>,
    /// Bot ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot_id: Option<JsonValue>,
}
redacted_debug!(GetRestrictedModeWhiteListBot);

impl GetRestrictedModeWhiteListBot {
    /// Interpret `bot_id` using the kind supplied by the platform.
    pub fn identity(&self) -> Result<Option<ActorId>, LarkError> {
        ActorId::from_wire(self.bot_id_type.as_ref(), self.bot_id.as_ref())
    }
}

/// Get restricted mode white list user.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct GetRestrictedModeWhiteListUser {
    /// User ID type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id_type: Option<JsonValue>,
    /// User ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<JsonValue>,
}
redacted_debug!(GetRestrictedModeWhiteListUser);

impl GetRestrictedModeWhiteListUser {
    /// Interpret `user_id` using the kind supplied by the platform.
    pub fn identity(&self) -> Result<Option<ActorId>, LarkError> {
        ActorId::from_wire(self.user_id_type.as_ref(), self.user_id.as_ref())
    }
}

/// Restricted mode white list setting.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct RestrictedModeWhiteListSetting {
    /// Level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    /// Add user IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_user_ids: Option<Vec<String>>,
    /// Del user IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub del_user_ids: Option<Vec<String>>,
    /// Add bot IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_bot_ids: Option<Vec<String>>,
    /// Del bot IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub del_bot_ids: Option<Vec<String>>,
    /// Users.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<GetRestrictedModeWhiteListUser>>,
    /// Bots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bots: Option<Vec<GetRestrictedModeWhiteListBot>>,
    /// Hit whitelist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hit_whitelist: Option<bool>,
}
redacted_debug!(RestrictedModeWhiteListSetting);
