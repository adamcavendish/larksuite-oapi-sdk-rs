use serde::Deserialize;

use super::{ChatMembersResource, FileResource};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_json_options, validate_path_id};
use crate::transport::{explicit_user_or_tenant_token, uses_managed_tokens};

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ChatBot {
    /// The bot's open ID.
    pub bot_id: Option<String>,
    pub bot_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListChatBotsRespData {
    pub items: Option<Vec<ChatBot>>,
}

impl_resp!(ListChatBotsResp, ListChatBotsRespData);

/// Identifies the message or message link that supplied a folder's file key.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum MessageFolderSource<'a> {
    /// Message ID.
    Message(&'a str),
    /// Message link token.
    MessageLink(&'a str),
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MessageFolderItem {
    pub file_key: Option<String>,
    pub name: Option<String>,
    pub is_folder: Option<bool>,
    pub size: Option<String>,
    pub mimetype: Option<String>,
    pub parent_folder_key: Option<String>,
    pub children_count: Option<String>,
    pub children: Option<Vec<MessageFolderItem>>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct GetMessageFolderRespData {
    pub items: Option<Vec<MessageFolderItem>>,
    /// The service may report more children than it includes in the response.
    pub all_count: Option<String>,
}

impl_resp!(GetMessageFolderResp, GetMessageFolderRespData);

fn validate_read(config: &Config, option: &RequestOption) -> Result<(), LarkError> {
    validate_json_options(config, option)?;
    if explicit_user_or_tenant_token(option)
        .map_or(!uses_managed_tokens(config), |t| t.trim().is_empty())
    {
        return Err(LarkError::IllegalParam(
            "a user or tenant access token is required".into(),
        ));
    }
    Ok(())
}

impl ChatMembersResource<'_> {
    /// List the bots in a chat as a user or bot who belongs to that chat.
    /// A suitable scope is `im:chat.members:read`.
    pub async fn bots(
        &self,
        chat_id: &str,
        option: &RequestOption,
    ) -> Result<ListChatBotsResp, LarkError> {
        validate_read(self.config, option)?;
        validate_path_id("chat_id", chat_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/chats/:chat_id/members/bots",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("chat_id", chat_id)
        .send_response::<ListChatBotsRespData, ListChatBotsResp>()
        .await
    }
}

impl FileResource<'_> {
    /// Browse a message folder with a user or tenant token and a scope such
    /// as `im:message.history:readonly`. Pass `Some(true)` for a recursive tree.
    pub async fn folder(
        &self,
        file_key: &str,
        source: MessageFolderSource<'_>,
        recursive: Option<bool>,
        option: &RequestOption,
    ) -> Result<GetMessageFolderResp, LarkError> {
        validate_read(self.config, option)?;
        validate_path_id("file_key", file_key)?;
        let (source_type, source_id) = match source {
            MessageFolderSource::Message(id) => ("message", id),
            MessageFolderSource::MessageLink(token) => ("messagelink", token),
        };
        if source_id.trim().is_empty() {
            return Err(LarkError::IllegalParam("srcid is required".into()));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/files/:file_key/folder",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("file_key", file_key)
        .query("srctype", source_type)
        .query("srcid", source_id)
        .query("recursive", recursive)
        .send_response::<GetMessageFolderRespData, GetMessageFolderResp>()
        .await
    }
}
