use serde::{Deserialize, Serialize};

use super::{ChatResource, GetChatRespData, GetMessageResp, GetMessageRespData, MessageResource};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{ChatId, MessageId};
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_or_tenant_json};

const MAX_BATCH_IDS: usize = 50;

pub(super) fn valid_id(id: &str, prefix: &str) -> bool {
    id.starts_with(prefix) && id.len() > prefix.len() && !id.contains(char::is_whitespace)
}

fn batch_ids<T>(
    ids: impl IntoIterator<Item = T>,
    prefix: &str,
    as_str: fn(&T) -> &str,
) -> Result<Vec<T>, LarkError> {
    let ids: Vec<T> = ids.into_iter().take(MAX_BATCH_IDS + 1).collect();
    if !(1..=MAX_BATCH_IDS).contains(&ids.len()) {
        return Err(LarkError::out_of_range(
            "ids",
            format!("expected between 1 and {MAX_BATCH_IDS} IDs"),
        ));
    }
    if ids.iter().any(|id| !valid_id(as_str(id), prefix)) {
        return Err(LarkError::invalid("ids", format!("expected a {prefix} ID")));
    }
    Ok(ids)
}

/// A single batch of message IDs for [`MessageResource::mget`].
#[derive(Debug, Clone)]
#[must_use]
pub struct MgetMessageQuery {
    message_ids: Vec<MessageId>,
    with_sender_name: Option<bool>,
    raw_card_content: bool,
}

impl MgetMessageQuery {
    /// Accepts 1–50 `om_` IDs. Repeated IDs count toward the limit.
    pub fn new(message_ids: impl IntoIterator<Item = MessageId>) -> Result<Self, LarkError> {
        Ok(Self {
            message_ids: batch_ids(message_ids, "om_", MessageId::as_str)?,
            with_sender_name: None,
            raw_card_content: false,
        })
    }

    /// Request sender names and bot open IDs. Omitted by default.
    pub fn with_sender_name(mut self, enabled: bool) -> Self {
        self.with_sender_name = Some(enabled);
        self
    }

    /// Request raw card content. False leaves the platform default in effect.
    pub fn raw_card_content(mut self, enabled: bool) -> Self {
        self.raw_card_content = enabled;
        self
    }
}

/// A single batch of chat IDs for [`ChatResource::batch_query`].
#[derive(Debug, Clone, Serialize)]
#[must_use]
pub struct BatchQueryChatReqBody {
    chat_ids: Vec<ChatId>,
}

impl BatchQueryChatReqBody {
    /// Accepts 1–50 `oc_` IDs. Repeated IDs count toward the limit.
    pub fn new(chat_ids: impl IntoIterator<Item = ChatId>) -> Result<Self, LarkError> {
        Ok(Self {
            chat_ids: batch_ids(chat_ids, "oc_", ChatId::as_str)?,
        })
    }
}

/// Chat details returned by [`ChatResource::batch_query`].
#[derive(Debug, Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct BatchQueryChatRespData {
    /// Match by `chat_id`. The server can omit chats or return them in any order.
    pub items: Option<Vec<GetChatRespData>>,
}

impl_resp!(BatchQueryChatResp, BatchQueryChatRespData, redacted);

impl MessageResource<'_> {
    /// Fetch up to 50 messages with a user or tenant token.
    ///
    /// Match returned items by `message_id`. The server may omit messages or
    /// reorder them. This read does not fetch reactions, replies or attachments.
    pub async fn mget(
        &self,
        query: &MgetMessageQuery,
        option: &RequestOption,
    ) -> Result<GetMessageResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/messages/mget",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query_values(
            "message_ids",
            Some(query.message_ids.iter().map(MessageId::as_str)),
        )
        .query("with_sender_name", query.with_sender_name)
        .query(
            "card_msg_content_type",
            query.raw_card_content.then_some("raw_card_content"),
        )
        .send_response::<GetMessageRespData, GetMessageResp>()
        .await
    }
}

impl ChatResource<'_> {
    /// Read up to 50 chats with a user or tenant token and `im:chat:read`.
    ///
    /// User identifiers in the result are open IDs. This read uses the
    /// configured retry policy even though the platform requires POST.
    pub async fn batch_query(
        &self,
        body: &BatchQueryChatReqBody,
        option: &RequestOption,
    ) -> Result<BatchQueryChatResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v1/chats/batch_query",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", "open_id")
        .json_body(body)?
        .send_response::<BatchQueryChatRespData, BatchQueryChatResp>()
        .await
    }
}
