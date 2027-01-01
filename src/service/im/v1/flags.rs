use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::V1;
use crate::JsonValue;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{MessageId, ReceivedId};
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest, validate_user_json};

/// A personal flag to create or cancel. Each variant takes an `om_` message ID,
/// including the two feed variants that refer to the root message of a thread.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum FlagTarget<'a> {
    /// Flag the message itself.
    Message(&'a MessageId),
    /// Flag a thread in a topic-style chat in the user's feed.
    TopicThread(&'a MessageId),
    /// Flag a thread in a regular chat in the user's feed.
    MessageThread(&'a MessageId),
}

#[derive(Serialize)]
struct FlagWriteItem<'a> {
    item_id: &'a str,
    item_type: &'static str,
    flag_type: &'static str,
}

#[derive(Serialize)]
struct FlagWrite<'a> {
    flag_items: [FlagWriteItem<'a>; 1],
}

impl<'a> FlagTarget<'a> {
    fn body(self) -> Result<FlagWrite<'a>, LarkError> {
        // The API accepts three pairs of string codes. Keep them coupled.
        let (id, item_type, flag_type) = match self {
            Self::Message(id) => (id, "0", "2"),
            Self::TopicThread(id) => (id, "4", "1"),
            Self::MessageThread(id) => (id, "11", "1"),
        };
        let item_id = id.as_str();
        if !item_id.starts_with("om_") || item_id.len() == 3 {
            return Err(LarkError::invalid(
                "message_id",
                "expected an om_ message ID",
            ));
        }
        Ok(FlagWrite {
            flag_items: [FlagWriteItem {
                item_id,
                item_type,
                flag_type,
            }],
        })
    }
}

/// An active or canceled personal flag, with the original server codes.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FlagItem {
    /// Identifier returned for the flagged item.
    pub item_id: Option<String>,
    /// Item type, including `0` (message), `4` (topic) and `11` (message thread).
    pub item_type: Option<String>,
    /// Flag type, including `1` (feed) and `2` (message).
    pub flag_type: Option<String>,
    /// Creation timestamp as returned by the service.
    pub create_time: Option<String>,
    /// Last update timestamp as returned by the service.
    pub update_time: Option<String>,
}

/// A message embedded by the flag service. Content depends on the message type.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FlagMessage {
    /// Identifier used to associate the message with a flag.
    #[serde(default)]
    pub message_id: ReceivedId<MessageId>,
    /// Inline message content, when supplied.
    pub content: Option<JsonValue>,
    /// Additional message fields, including any nested body.
    #[serde(flatten)]
    pub fields: BTreeMap<String, JsonValue>,
}

/// One page of the user's personal flags.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListFlagsRespData {
    /// Active flags on this page.
    pub flag_items: Option<Vec<FlagItem>>,
    /// Canceled flags on this page.
    pub delete_flag_items: Option<Vec<FlagItem>>,
    /// Messages included in this response without additional lookups.
    pub messages: Option<Vec<FlagMessage>>,
    /// Whether more pages are available.
    pub has_more: Option<bool>,
    /// Raw cursor, including any value returned on the last page.
    pub page_token: Option<String>,
}

impl ListFlagsRespData {
    /// Return the continuation cursor even for a page containing only cancellations.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

impl_resp!(ListFlagsResp, ListFlagsRespData, redacted);
impl_resp!(ChangeFlagResp, JsonValue, redacted);

/// Personal message and thread flags. All operations require a user token.
pub struct FlagsResource<'a> {
    config: &'a Config,
}

impl<'a> V1<'a> {
    /// Access the current user's flags.
    pub fn flags(&self) -> FlagsResource<'a> {
        FlagsResource {
            config: self.message.config,
        }
    }
}

impl FlagsResource<'_> {
    /// Read one page with `im:feed.flag:read`. Page size is 1–50, default 50.
    /// No messages or chats are fetched separately.
    pub async fn list(
        &self,
        page: PageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListFlagsResp, LarkError> {
        validate_user_json(self.config, option)?;
        let size = page.page_size.unwrap_or(50);
        if !(1..=50).contains(&size) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 50",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/flags",
            vec![AccessTokenType::User],
            option,
        )
        .query("page_size", size)
        // The first request must include an empty cursor.
        .query("page_token", page.page_token.unwrap_or_default())
        .send_response::<ListFlagsRespData, ListFlagsResp>()
        .await
    }

    /// Create one flag with `im:feed.flag:write`. Sends a single write attempt.
    pub async fn create(
        &self,
        target: FlagTarget<'_>,
        option: &RequestOption,
    ) -> Result<ChangeFlagResp, LarkError> {
        self.change("/open-apis/im/v1/flags", target, option).await
    }

    /// Cancel only the specified flag with `im:feed.flag:write`, without replay.
    pub async fn cancel(
        &self,
        target: FlagTarget<'_>,
        option: &RequestOption,
    ) -> Result<ChangeFlagResp, LarkError> {
        self.change("/open-apis/im/v1/flags/cancel", target, option)
            .await
    }

    async fn change(
        &self,
        path: &'static str,
        target: FlagTarget<'_>,
        option: &RequestOption,
    ) -> Result<ChangeFlagResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .json_body(&target.body()?)?
        .without_replay()
        .send_response::<JsonValue, ChangeFlagResp>()
        .await
    }
}
