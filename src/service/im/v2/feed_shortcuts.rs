use serde::{Deserialize, Serialize};

use super::V2;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::ChatId;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};

/// Where to insert new chat shortcuts in the current user's feed.
#[derive(Debug, Clone, Copy)]
pub enum FeedShortcutPosition {
    /// Insert at the beginning.
    Head,
    /// Append at the end.
    Tail,
}

/// A shortcut returned in a list or a failed write.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FeedShortcut {
    /// Open chat ID for a chat shortcut.
    pub feed_card_id: Option<String>,
    /// Server type code. A chat has type 1.
    #[serde(rename = "type")]
    pub type_: Option<i64>,
}

/// One page in the current version of the user's shortcut list.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListFeedShortcutsRespData {
    /// Shortcuts in server order.
    pub shortcuts: Option<Vec<FeedShortcut>>,
    /// Whether more pages are available.
    pub has_more: Option<bool>,
    /// Opaque cursor tied to the current list version.
    pub page_token: Option<String>,
}

impl ListFeedShortcutsRespData {
    /// Return a nonempty continuation cursor when more pages are available.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

/// A shortcut the service could not add or remove.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FailedFeedShortcut {
    /// Echoed shortcut, which may omit fields.
    pub shortcut: Option<FeedShortcut>,
    /// Numeric failure reason, including unknown values.
    pub reason: Option<i64>,
}

/// Per-item results for a batch of chat shortcuts.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ChangeFeedShortcutsRespData {
    /// Check this list even when the top-level API code is zero.
    pub failed_shortcuts: Option<Vec<FailedFeedShortcut>>,
}

impl_resp_v2!(ListFeedShortcutsResp, ListFeedShortcutsRespData, redacted);
impl_resp_v2!(
    ChangeFeedShortcutsResp,
    ChangeFeedShortcutsRespData,
    redacted
);

#[derive(Serialize)]
struct ChatShortcut<'a> {
    feed_card_id: &'a str,
    #[serde(rename = "type")]
    type_: u8,
}

#[derive(Serialize)]
struct ShortcutWrite<'a> {
    shortcuts: Vec<ChatShortcut<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_header: Option<bool>,
}

impl<'a> ShortcutWrite<'a> {
    fn new(
        chat_ids: &'a [ChatId],
        position: Option<FeedShortcutPosition>,
    ) -> Result<Self, LarkError> {
        let mut shortcuts: Vec<ChatShortcut<'a>> = Vec::new();
        for id in chat_ids {
            let id = id.as_str();
            if !id.starts_with("oc_") || id.len() == 3 {
                return Err(LarkError::invalid("chat_id", "expected an oc_ chat ID"));
            }
            if shortcuts.iter().any(|entry| entry.feed_card_id == id) {
                continue;
            }
            if shortcuts.len() == 10 {
                return Err(LarkError::out_of_range(
                    "chat_ids",
                    "at most 10 distinct chat IDs are allowed",
                ));
            }
            shortcuts.push(ChatShortcut {
                feed_card_id: id,
                type_: 1,
            });
        }
        if shortcuts.is_empty() {
            return Err(LarkError::missing(
                "chat_ids",
                "at least one chat ID is required",
            ));
        }
        Ok(Self {
            shortcuts,
            is_header: position.map(|p| matches!(p, FeedShortcutPosition::Head)),
        })
    }
}

/// The current user's feed shortcuts. All operations require a user token.
pub struct FeedShortcutsResource<'a> {
    config: &'a Config,
}

impl<'a> V2<'a> {
    /// Access the user's chat shortcuts.
    pub fn feed_shortcuts(&self) -> FeedShortcutsResource<'a> {
        FeedShortcutsResource {
            config: self.feed_card.config,
        }
    }
}

impl FeedShortcutsResource<'_> {
    /// Read one page with `im:feed.shortcut:read`, without fetching chat details.
    /// Pass `None` for the first page. A stale cursor error is returned to the caller.
    pub async fn list(
        &self,
        page_token: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListFeedShortcutsResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v2/feed_shortcuts",
            vec![AccessTokenType::User],
            option,
        )
        .query("page_token", page_token.filter(|token| !token.is_empty()))
        .send_v2_response::<ListFeedShortcutsRespData, ListFeedShortcutsResp>()
        .await
    }

    /// Add 1–10 distinct chats in first-seen order with `im:feed.shortcut:write`.
    /// Sent once. Inspect `failed_shortcuts` for individual failures.
    pub async fn create(
        &self,
        chat_ids: &[ChatId],
        position: FeedShortcutPosition,
        option: &RequestOption,
    ) -> Result<ChangeFeedShortcutsResp, LarkError> {
        self.change(
            "/open-apis/im/v2/feed_shortcuts",
            chat_ids,
            Some(position),
            option,
        )
        .await
    }

    /// Remove 1–10 distinct chats with `im:feed.shortcut:write`.
    /// Sent once. Inspect `failed_shortcuts` for individual failures.
    pub async fn remove(
        &self,
        chat_ids: &[ChatId],
        option: &RequestOption,
    ) -> Result<ChangeFeedShortcutsResp, LarkError> {
        self.change(
            "/open-apis/im/v2/feed_shortcuts/remove",
            chat_ids,
            None,
            option,
        )
        .await
    }

    async fn change(
        &self,
        path: &'static str,
        chat_ids: &[ChatId],
        position: Option<FeedShortcutPosition>,
        option: &RequestOption,
    ) -> Result<ChangeFeedShortcutsResp, LarkError> {
        validate_user_json(self.config, option)?;
        let body = ShortcutWrite::new(chat_ids, position)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .json_body(&body)?
        .without_replay()
        .send_v2_response::<ChangeFeedShortcutsRespData, ChangeFeedShortcutsResp>()
        .await
    }
}
