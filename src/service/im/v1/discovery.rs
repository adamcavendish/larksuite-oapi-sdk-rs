use serde::Deserialize;

use super::{ChatMembersResource, FileResource, ListMember};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{AppId, ChatId, FileKey, MessageId, OpenBotId, ReceivedId};
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest, validate_user_or_tenant_json};

/// A kind of chat member to include in a member list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChatMemberType {
    /// People in the chat.
    User,
    /// Bots in the chat.
    Bot,
}

/// Filters and pagination for [`ChatMembersResource::list`].
#[derive(Debug, Clone, Copy)]
#[must_use]
pub struct ListChatMembersQuery<'a> {
    chat_id: &'a ChatId,
    member_id_type: &'a str,
    member_types: Option<&'static str>,
    page: PageQuery<'a>,
}

impl<'a> ListChatMembersQuery<'a> {
    /// List all member types using open IDs and a page size of 20.
    pub fn new(chat_id: &'a ChatId) -> Self {
        Self {
            chat_id,
            member_id_type: "open_id",
            member_types: None,
            page: PageQuery::new(),
        }
    }

    /// Request `open_id`, `union_id` or `user_id` values for member IDs.
    pub fn member_id_type(mut self, id_type: &'a str) -> Self {
        self.member_id_type = id_type;
        self
    }

    /// Select users, bots or both. An empty selection removes the filter.
    pub fn member_types(mut self, types: impl IntoIterator<Item = ChatMemberType>) -> Self {
        let (mut users, mut bots) = (false, false);
        for kind in types {
            match kind {
                ChatMemberType::User => users = true,
                ChatMemberType::Bot => bots = true,
            }
        }
        self.member_types = match (users, bots) {
            (true, true) => Some("user,bot"),
            (true, false) => Some("user"),
            (false, true) => Some("bot"),
            (false, false) => None,
        };
        self
    }

    /// Set the page size (1–100) and optional opaque cursor.
    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }
}

/// A bot returned alongside users by [`ChatMembersResource::list`].
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct ChatBotMember {
    /// Member ID in the requested format.
    pub member_id: Option<String>,
    /// Application that owns the bot.
    #[serde(default)]
    pub app_id: ReceivedId<AppId>,
    /// Bot display name.
    pub name: Option<String>,
}

redacted_debug!(ChatBotMember);

/// A server-side limit that prevented a complete member listing.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ChatMemberTruncation {
    /// Affected member type as reported by the server.
    pub member_type: Option<String>,
    /// Maximum number of members returned for this type.
    pub limit: Option<i64>,
}

/// One page of users and bots with independent server totals.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListChatMembersRespData {
    /// Users on this page.
    pub users: Option<Vec<ListMember>>,
    /// Bots on this page.
    pub bots: Option<Vec<ChatBotMember>>,
    /// Server-reported user count across pages.
    pub user_total: Option<i64>,
    /// Server-reported bot count across pages.
    pub bot_total: Option<i64>,
    /// A nonempty list means the server capped the results, even on the last page.
    pub truncations: Option<Vec<ChatMemberTruncation>>,
    /// Whether another page is available.
    pub has_more: Option<bool>,
    /// Raw cursor returned by the server.
    pub page_token: Option<String>,
}

impl ListChatMembersRespData {
    /// Return a usable continuation cursor even if one member type is absent.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

impl_resp!(ListChatMembersResp, ListChatMembersRespData, redacted);

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ChatBot {
    /// The bot's open ID.
    #[serde(default)]
    pub bot_id: ReceivedId<OpenBotId>,
    pub bot_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListChatBotsRespData {
    pub items: Option<Vec<ChatBot>>,
}

impl_resp!(ListChatBotsResp, ListChatBotsRespData, redacted);

/// Identifies the message or message link that supplied a folder's file key.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum MessageFolderSource<'a> {
    /// Message ID.
    Message(&'a MessageId),
    /// Message link token.
    MessageLink(&'a str),
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MessageFolderItem {
    #[serde(default)]
    pub file_key: ReceivedId<FileKey>,
    pub name: Option<String>,
    pub is_folder: Option<bool>,
    pub size: Option<String>,
    pub mimetype: Option<String>,
    #[serde(default)]
    pub parent_folder_key: ReceivedId<FileKey>,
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

impl_resp!(GetMessageFolderResp, GetMessageFolderRespData, redacted);

impl ChatMembersResource<'_> {
    /// List one page of users and bots with a user or tenant token and
    /// `im:chat.members:read`. The caller must belong to the chat.
    ///
    /// Check [`ListChatMembersRespData::truncations`] on the last page.
    /// Paging further cannot recover members withheld by a server limit.
    pub async fn list(
        &self,
        query: &ListChatMembersQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListChatMembersResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        if !matches!(query.member_id_type, "open_id" | "union_id" | "user_id") {
            return Err(LarkError::invalid_parameter("member_id_type"));
        }
        let page_size = query.page.page_size.unwrap_or(20);
        if !(1..=100).contains(&page_size) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 100",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/chats/:chat_id/members/list",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("chat_id", query.chat_id.as_str())
        .query("member_id_type", query.member_id_type)
        .query("member_types", query.member_types)
        .query("page_size", page_size)
        .query(
            "page_token",
            query.page.page_token.filter(|token| !token.is_empty()),
        )
        .send_response::<ListChatMembersRespData, ListChatMembersResp>()
        .await
    }

    /// List the bots in a chat as a user or bot who belongs to that chat.
    /// A suitable scope is `im:chat.members:read`.
    pub async fn bots(
        &self,
        chat_id: &ChatId,
        option: &RequestOption,
    ) -> Result<ListChatBotsResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/chats/:chat_id/members/bots",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("chat_id", chat_id.as_str())
        .send_response::<ListChatBotsRespData, ListChatBotsResp>()
        .await
    }
}

impl FileResource<'_> {
    /// Browse a message folder with a user or tenant token and a scope such
    /// as `im:message.history:readonly`. Pass `Some(true)` for a recursive tree.
    pub async fn folder(
        &self,
        file_key: &FileKey,
        source: MessageFolderSource<'_>,
        recursive: Option<bool>,
        option: &RequestOption,
    ) -> Result<GetMessageFolderResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        let (source_type, source_id) = match source {
            MessageFolderSource::Message(id) => ("message", id.as_str()),
            MessageFolderSource::MessageLink(token) => ("messagelink", token),
        };
        if source_id.trim().is_empty() {
            return Err(LarkError::missing_parameter("srcid"));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/files/:file_key/folder",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("file_key", file_key.as_str())
        .query("srctype", source_type)
        .query("srcid", source_id)
        .query("recursive", recursive)
        .send_response::<GetMessageFolderRespData, GetMessageFolderResp>()
        .await
    }
}
