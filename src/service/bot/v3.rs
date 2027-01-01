//! Per-user bot menus, independent of Bot v4 search.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::JsonValue;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_tenant_json};

/// Which namespace identifies the user whose menu is being managed.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum BotMenuUserIdType {
    /// Application-scoped ID (the platform default).
    OpenId,
    /// Developer-scoped ID.
    UnionId,
    /// Tenant-scoped ID.
    UserId,
}

impl BotMenuUserIdType {
    fn as_str(self) -> &'static str {
        match self {
            Self::OpenId => "open_id",
            Self::UnionId => "union_id",
            Self::UserId => "user_id",
        }
    }
}

/// A menu belongs to one user. Omit the ID type to use the platform default.
#[derive(Clone, Copy)]
#[must_use]
pub struct BotMenuUser<'a> {
    user_id: &'a str,
    id_type: Option<BotMenuUserIdType>,
}

impl<'a> BotMenuUser<'a> {
    /// Select a user by their original, unencoded ID.
    pub fn new(user_id: &'a str) -> Self {
        Self {
            user_id,
            id_type: None,
        }
    }

    /// Explicitly select an ID namespace.
    pub fn id_type(mut self, id_type: BotMenuUserIdType) -> Self {
        self.id_type = Some(id_type);
        self
    }
}

/// A menu visible to one user, with at most 100 items across three levels.
#[derive(Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BotMenu {
    /// Optional platform menu ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot_menu_id: Option<String>,
    /// Up to five top-level items.
    #[serde(default)]
    pub bot_menu_items: Vec<BotMenuItem>,
}
redacted_debug!(BotMenu);

impl BotMenu {
    /// Create a menu with the given top-level items.
    pub fn new(items: Vec<BotMenuItem>) -> Self {
        Self {
            bot_menu_id: None,
            bot_menu_items: items,
        }
    }

    fn validate(&self) -> Result<(), LarkError> {
        let mut total = 0;
        validate_items(&self.bot_menu_items, &[5, 30, 3], &mut total)
    }
}

/// One item with either child items or one or more click actions.
#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BotMenuItem {
    /// Default display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Localized names keyed by locale, each 2–60 characters.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub i18n_name: BTreeMap<String, String>,
    /// Optional prefix icon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<BotMenuIcon>,
    /// Click reporting tag, at most 20 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// Click actions, mutually exclusive with children.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behaviors: Option<BotMenuBehaviors>,
    /// Second- or third-level submenu.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<BotMenuItem>>,
}
redacted_debug!(BotMenuItem);

impl BotMenuItem {
    /// Create a first- or second-level action item.
    pub fn actions(name: impl Into<String>, actions: Vec<BotMenuBehavior>) -> Self {
        Self {
            name: Some(name.into()),
            behaviors: Some(BotMenuBehaviors::List(actions)),
            ..Self::default()
        }
    }

    /// Create a third-level item with its single action.
    pub fn leaf(name: impl Into<String>, action: BotMenuBehavior) -> Self {
        Self {
            name: Some(name.into()),
            behaviors: Some(BotMenuBehaviors::Single(Box::new(action))),
            ..Self::default()
        }
    }

    /// Create an item opening a submenu.
    pub fn submenu(name: impl Into<String>, children: Vec<Self>) -> Self {
        Self {
            name: Some(name.into()),
            children: Some(children),
            ..Self::default()
        }
    }
}

/// Go Bot v3 encodes the same field differently at the deepest level.
#[derive(Clone, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum BotMenuBehaviors {
    /// Action array at levels one and two.
    List(Vec<BotMenuBehavior>),
    /// Single action object at level three.
    Single(Box<BotMenuBehavior>),
}
redacted_debug!(BotMenuBehaviors);

/// An action performed when a user selects the item.
#[derive(Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BotMenuBehavior {
    /// Wire action type, preserving unfamiliar values on reads.
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Client destinations for a `target` action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<BotMenuRedirectLink>,
    /// Callback key for an `event_key` action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_key: Option<String>,
    /// Exactly one action must be primary when multiple actions are set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_primary: Option<bool>,
}
redacted_debug!(BotMenuBehavior);

impl BotMenuBehavior {
    fn new(kind: &str) -> Self {
        Self {
            kind: Some(kind.into()),
            target: None,
            event_key: None,
            is_primary: None,
        }
    }

    /// Open a client-specific link.
    pub fn target(link: BotMenuRedirectLink) -> Self {
        Self {
            target: Some(link),
            ..Self::new("target")
        }
    }

    /// Emit an `application.bot.menu_v6` event with this key (up to 20 characters).
    pub fn event(key: impl Into<String>) -> Self {
        Self {
            event_key: Some(key.into()),
            ..Self::new("event_key")
        }
    }

    /// Send the selected item's name to the conversation as the user.
    pub fn send_message() -> Self {
        Self::new("send_message")
    }

    /// Explicitly mark the action as primary or secondary.
    #[must_use]
    pub fn primary(mut self, primary: bool) -> Self {
        self.is_primary = Some(primary);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        match (self.kind.as_deref(), &self.event_key, &self.target) {
            (Some("send_message"), None, None) => Ok(()),
            (Some("event_key"), Some(key), None)
                if !key.trim().is_empty() && key.chars().count() <= 20 =>
            {
                Ok(())
            }
            (Some("target"), None, Some(link)) if link.is_valid() => Ok(()),
            _ => Err(LarkError::invalid(
                "action",
                "invalid bot menu action or payload",
            )),
        }
    }
}

/// Destinations for a link action. Supply at least one nonblank URL.
#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BotMenuRedirectLink {
    /// Fallback URL, up to 30 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub common_url: Option<String>,
    /// iOS URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ios_url: Option<String>,
    /// Android URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub android_url: Option<String>,
    /// Desktop URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pc_url: Option<String>,
    /// Browser URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web_url: Option<String>,
}
redacted_debug!(BotMenuRedirectLink);

impl BotMenuRedirectLink {
    /// Set the default destination.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            common_url: Some(url.into()),
            ..Self::default()
        }
    }

    fn is_valid(&self) -> bool {
        let urls = [
            &self.common_url,
            &self.ios_url,
            &self.android_url,
            &self.pc_url,
            &self.web_url,
        ];
        urls.iter().any(|url| url.is_some())
            && urls.into_iter().flatten().all(|url| !url.trim().is_empty())
            && self
                .common_url
                .as_ref()
                .is_none_or(|url| url.chars().count() <= 30)
    }
}

/// Prefix icon from the platform library or an uploaded image.
#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BotMenuIcon {
    /// Library icon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ud_icon: Option<BotMenuUdIcon>,
    /// Image key returned by image upload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_key: Option<String>,
}
redacted_debug!(BotMenuIcon);

impl BotMenuIcon {
    /// Use a library icon with an optional color.
    pub fn library(token: impl Into<String>, color: Option<String>) -> Self {
        Self {
            ud_icon: Some(BotMenuUdIcon {
                token: Some(token.into()),
                color,
            }),
            file_key: None,
        }
    }

    /// Use an uploaded image key.
    pub fn image(key: impl Into<String>) -> Self {
        Self {
            ud_icon: None,
            file_key: Some(key.into()),
        }
    }

    fn is_valid(&self) -> bool {
        match (&self.ud_icon, &self.file_key) {
            (Some(icon), None) => {
                icon.token
                    .as_deref()
                    .is_some_and(|token| !token.trim().is_empty())
                    && icon
                        .color
                        .as_ref()
                        .is_none_or(|color| !color.trim().is_empty())
            }
            (None, Some(key)) => !key.trim().is_empty(),
            _ => false,
        }
    }
}

/// Built-in icon and optional color.
#[derive(Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BotMenuUdIcon {
    /// Library identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// Library color name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}
redacted_debug!(BotMenuUdIcon);

fn validate_items(
    items: &[BotMenuItem],
    limits: &[usize],
    total: &mut usize,
) -> Result<(), LarkError> {
    let Some((&limit, deeper)) = limits.split_first() else {
        return Err(LarkError::out_of_range(
            "menu",
            "bot menu exceeds three levels",
        ));
    };
    *total += items.len();
    if items.is_empty() || items.len() > limit || *total > 100 {
        return Err(LarkError::out_of_range(
            "items",
            "invalid bot menu item count",
        ));
    }
    for item in items {
        if item
            .name
            .as_deref()
            .is_none_or(|name| name.trim().is_empty())
            || item.i18n_name.iter().any(|(locale, name)| {
                locale.trim().is_empty()
                    || name.trim().is_empty()
                    || !(2..=60).contains(&name.chars().count())
            })
            || item
                .tag
                .as_ref()
                .is_some_and(|tag| tag.chars().count() > 20)
            || item.icon.as_ref().is_some_and(|icon| !icon.is_valid())
        {
            return Err(LarkError::invalid("item", "invalid bot menu item metadata"));
        }
        match (&item.children, &item.behaviors) {
            (Some(children), None) => validate_items(children, deeper, total)?,
            (None, Some(BotMenuBehaviors::Single(action))) if deeper.is_empty() => {
                action.validate()?
            }
            (None, Some(BotMenuBehaviors::List(actions)))
                if !deeper.is_empty() && !actions.is_empty() =>
            {
                if actions.len() > 1
                    && actions
                        .iter()
                        .filter(|action| action.is_primary == Some(true))
                        .count()
                        != 1
                {
                    return Err(LarkError::missing(
                        "primary_action",
                        "multiple bot menu actions require one primary action",
                    ));
                }
                for action in actions {
                    action.validate()?;
                }
            }
            _ => {
                return Err(LarkError::conflict(
                    "submenu",
                    "expected either a submenu or actions matching the menu level",
                ));
            }
        }
    }
    Ok(())
}

/// A menu returned by a lookup or creation.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct BotMenuData {
    /// Menu visible to the selected user, if supplied.
    pub bot_menu: Option<BotMenu>,
}
redacted_debug!(BotMenuData);
impl_resp_v2!(BotMenuResp, BotMenuData, redacted);
impl_resp_v2!(DeleteBotMenuResp, JsonValue, redacted);

#[derive(Serialize)]
struct MenuBody<'a> {
    user_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    bot_menu: Option<&'a BotMenu>,
}

/// Bot v3 operations.
pub struct V3<'a> {
    /// Manage a menu visible to a single user.
    pub bot_menu: BotMenuResource<'a>,
}

impl<'a> V3<'a> {
    /// Borrow the client's configuration.
    pub fn new(config: &'a Config) -> Self {
        Self {
            bot_menu: BotMenuResource { config },
        }
    }
}

/// Per-user bot menus. All calls require a tenant token.
pub struct BotMenuResource<'a> {
    config: &'a Config,
}

impl BotMenuResource<'_> {
    fn request<'a>(
        &'a self,
        method: http::Method,
        user: BotMenuUser<'_>,
        option: &'a RequestOption,
    ) -> Result<RestRequest<'a>, LarkError> {
        validate_tenant_json(self.config, option)?;
        if user.user_id.trim().is_empty() {
            return Err(LarkError::missing("user_id", "user_id must not be blank"));
        }
        Ok(RestRequest::new(
            self.config,
            method,
            "/open-apis/bot/v3/bot_menu",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user.id_type.map(BotMenuUserIdType::as_str)))
    }

    /// Get the specified user's menu. Standard GET retries apply.
    pub async fn get(
        &self,
        user: BotMenuUser<'_>,
        option: &RequestOption,
    ) -> Result<BotMenuResp, LarkError> {
        self.request(http::Method::GET, user, option)?
            .query("user_id", user.user_id)
            .send_v2_response::<BotMenuData, BotMenuResp>()
            .await
    }

    /// Create the menu visible to this user. Sends once without retries or redirects.
    pub async fn set(
        &self,
        user: BotMenuUser<'_>,
        menu: &BotMenu,
        option: &RequestOption,
    ) -> Result<BotMenuResp, LarkError> {
        menu.validate()?;
        self.request(http::Method::POST, user, option)?
            .without_replay()
            .json_body(&MenuBody {
                user_id: user.user_id,
                bot_menu: Some(menu),
            })?
            .send_v2_response::<BotMenuData, BotMenuResp>()
            .await
    }

    /// Remove this user's menu. Sends once without retries or redirects.
    pub async fn delete(
        &self,
        user: BotMenuUser<'_>,
        option: &RequestOption,
    ) -> Result<DeleteBotMenuResp, LarkError> {
        self.request(http::Method::DELETE, user, option)?
            .without_replay()
            .json_body(&MenuBody {
                user_id: user.user_id,
                bot_menu: None,
            })?
            .send_v2_response::<JsonValue, DeleteBotMenuResp>()
            .await
    }
}
