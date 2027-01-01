use serde::{Deserialize, Serialize};

use super::ChatResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{ChatId, ReceivedId};
use crate::req::RequestOption;
use crate::service::common::{EmptyResp, RestRequest, validate_user_json};

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct GetChatNicknameRespData {
    /// An empty string means the caller has no nickname in this chat.
    pub nickname: Option<String>,
}

#[derive(Serialize)]
struct NicknameBody<'a> {
    nickname: &'a str,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ChatUserSetting {
    #[serde(default)]
    pub chat_id: ReceivedId<ChatId>,
    /// Mute ordinary messages, excluding @all.
    pub is_muted: Option<bool>,
    /// Mute @all mentions independently of ordinary messages.
    pub is_mute_at_all: Option<bool>,
}

/// A single chat's changes. Omitted settings keep their previous values.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct ChatUserSettingUpdate<'a> {
    pub chat_id: &'a ChatId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_muted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_mute_at_all: Option<bool>,
}

impl<'a> ChatUserSettingUpdate<'a> {
    pub fn new(chat_id: &'a ChatId) -> Self {
        Self {
            chat_id,
            is_muted: None,
            is_mute_at_all: None,
        }
    }

    pub fn is_muted(mut self, value: bool) -> Self {
        self.is_muted = Some(value);
        self
    }

    pub fn is_mute_at_all(mut self, value: bool) -> Self {
        self.is_mute_at_all = Some(value);
        self
    }
}

#[derive(Serialize)]
struct QuerySettingsBody<'a> {
    chat_ids: &'a [ChatId],
}

#[derive(Serialize)]
struct UpdateSettingsBody<'a> {
    chat_settings: &'a [ChatUserSettingUpdate<'a>],
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct InvalidChatSettingId {
    pub id: Option<String>,
    pub msg: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BatchQueryChatUserSettingsRespData {
    /// Match on chat ID because result order can differ from request order.
    pub items: Option<Vec<ChatUserSetting>>,
    pub invalid_ids: Option<Vec<InvalidChatSettingId>>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BatchUpdateChatUserSettingsRespData {
    /// The service reports only the failed chats.
    pub invalid_ids: Option<Vec<InvalidChatSettingId>>,
}

impl_resp!(GetChatNicknameResp, GetChatNicknameRespData, redacted);
impl_resp!(
    BatchQueryChatUserSettingsResp,
    BatchQueryChatUserSettingsRespData,
    redacted
);
impl_resp!(
    BatchUpdateChatUserSettingsResp,
    BatchUpdateChatUserSettingsRespData,
    redacted
);

fn validate_batch_size(len: usize) -> Result<(), LarkError> {
    if !(1..=10).contains(&len) {
        return Err(LarkError::out_of_range(
            "chats",
            "expected 1 to 10 chats per request",
        ));
    }
    Ok(())
}

impl ChatResource<'_> {
    /// Read the current user's nickname with `im:chat.nickname:read`.
    pub async fn get_nickname(
        &self,
        chat_id: &ChatId,
        option: &RequestOption,
    ) -> Result<GetChatNicknameResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/chats/:chat_id/nickname",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("chat_id", chat_id.as_str())
        .send_response::<GetChatNicknameRespData, GetChatNicknameResp>()
        .await
    }

    /// Set the current user's nickname with `im:chat.nickname:write`.
    /// Accepts 1 to 300 UTF-8 bytes. Use [`Self::delete_nickname`] to clear it.
    /// After an ambiguous failure, check [`Self::get_nickname`] before retrying.
    pub async fn update_nickname(
        &self,
        chat_id: &ChatId,
        nickname: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        if !(1..=300).contains(&nickname.len()) {
            return Err(LarkError::out_of_range(
                "nickname",
                "nickname must be 1 to 300 bytes",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/im/v1/chats/:chat_id/nickname",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("chat_id", chat_id.as_str())
        .json_body(&NicknameBody { nickname })?
        .without_replay()
        .send_empty()
        .await
    }

    /// Clear the current user's nickname once with `im:chat.nickname:write`.
    pub async fn delete_nickname(
        &self,
        chat_id: &ChatId,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/im/v1/chats/:chat_id/nickname",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("chat_id", chat_id.as_str())
        .without_replay()
        .send_empty()
        .await
    }

    /// Read the current user's preferences for up to ten chats with
    /// `im:chat.user_setting:read`. Check `invalid_ids` for partial failures.
    pub async fn batch_query_user_settings(
        &self,
        chat_ids: &[ChatId],
        option: &RequestOption,
    ) -> Result<BatchQueryChatUserSettingsResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_batch_size(chat_ids.len())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v1/chat_user_setting/batch_query",
            vec![AccessTokenType::User],
            option,
        )
        .json_body(&QuerySettingsBody { chat_ids })?
        .send_response::<BatchQueryChatUserSettingsRespData, BatchQueryChatUserSettingsResp>()
        .await
    }

    /// Change the current user's preferences once with `im:chat.user_setting:write`.
    /// Set at least one flag per chat. The service keeps the first update for
    /// each ID and reports invalid entries in `invalid_ids`. Query current
    /// settings before retrying an ambiguous failure.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::im::ChatUserSettingUpdate;
    /// # async fn example(client: &LarkClient, token: String) -> Result<(), LarkError> {
    /// let option = RequestOption { user_access_token: Some(token), ..Default::default() };
    /// let chat = "oc_chat".parse()?;
    /// let updates = [ChatUserSettingUpdate::new(&chat).is_muted(true).is_mute_at_all(false)];
    /// let response = client.im().chat.batch_update_user_settings(&updates, &option).await?;
    /// let failed = response.data.and_then(|data| data.invalid_ids);
    /// # Ok(())
    /// # }
    /// ```
    pub async fn batch_update_user_settings(
        &self,
        chat_settings: &[ChatUserSettingUpdate<'_>],
        option: &RequestOption,
    ) -> Result<BatchUpdateChatUserSettingsResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_batch_size(chat_settings.len())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v1/chat_user_setting/batch_update",
            vec![AccessTokenType::User],
            option,
        )
        .json_body(&UpdateSettingsBody { chat_settings })?
        .without_replay()
        .send_response::<BatchUpdateChatUserSettingsRespData, BatchUpdateChatUserSettingsResp>()
        .await
    }
}
