use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{AppId, ChatId, ReceivedId};
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest};

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListChatJoinRequestsQuery<'a> {
    pub chat_id: &'a ChatId,
    /// ID format for applicants and inviters (`open_id`, `union_id`, or `user_id`).
    pub member_id_type: Option<&'a str>,
    pub page: PageQuery<'a>,
}

impl<'a> ListChatJoinRequestsQuery<'a> {
    pub fn new(chat_id: &'a ChatId) -> Self {
        Self {
            chat_id,
            member_id_type: None,
            page: PageQuery::new(),
        }
    }

    pub fn member_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.member_id_type = value.into();
        self
    }

    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }
}

#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ChatJoinRequestMember {
    pub member_id: Option<String>,
    pub member_type: Option<String>,
    /// Application ID of a bot inviter, whose member ID may be absent.
    #[serde(default)]
    pub app_id: ReceivedId<AppId>,
    pub name: Option<String>,
}

redacted_debug!(ChatJoinRequestMember);

#[derive(Debug, Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ChatJoinRequest {
    /// The applicant's member ID identifies the request when handling it.
    pub applicant: Option<ChatJoinRequestMember>,
    pub inviter: Option<ChatJoinRequestMember>,
    pub reason: Option<String>,
    pub apply_source: Option<String>,
    /// Application time as Unix seconds.
    pub apply_time: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ListChatJoinRequestsRespData {
    pub items: Option<Vec<ChatJoinRequest>>,
    pub page_token: Option<String>,
    pub has_more: Option<bool>,
    pub total: Option<i64>,
}

impl ListChatJoinRequestsRespData {
    /// Returns the opaque cursor for the next page. Use this method to stop when
    /// `has_more` is false, even if the final page contains a `page_token`.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatJoinRequestAction {
    Approve,
    Reject,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct ChatJoinRequestDecision<'a> {
    pub member_id: &'a str,
    pub action: ChatJoinRequestAction,
}

impl<'a> ChatJoinRequestDecision<'a> {
    pub fn new(member_id: &'a str, action: ChatJoinRequestAction) -> Self {
        Self { member_id, action }
    }
}

#[derive(Serialize)]
struct HandleChatJoinRequestsBody<'a> {
    items: &'a [ChatJoinRequestDecision<'a>],
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub enum ChatJoinRequestStatus {
    Success,
    Failed,
    AlreadyHandled,
    Other(String),
}

impl From<String> for ChatJoinRequestStatus {
    fn from(value: String) -> Self {
        match value.as_str() {
            "success" => Self::Success,
            "failed" => Self::Failed,
            "already_handled" => Self::AlreadyHandled,
            _ => Self::Other(value),
        }
    }
}

#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ChatJoinRequestResult {
    pub member_id: Option<String>,
    pub action: Option<String>,
    pub result: Option<ChatJoinRequestStatus>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

redacted_debug!(ChatJoinRequestResult);

#[derive(Debug, Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct HandleChatJoinRequestsRespData {
    /// Results in the same order as the submitted decisions.
    pub results: Option<Vec<ChatJoinRequestResult>>,
}

impl_resp!(
    ListChatJoinRequestsResp,
    ListChatJoinRequestsRespData,
    redacted
);
impl_resp!(
    HandleChatJoinRequestsResp,
    HandleChatJoinRequestsRespData,
    redacted
);

pub struct ChatJoinRequestsResource<'a> {
    pub(super) config: &'a Config,
}

impl ChatJoinRequestsResource<'_> {
    /// Lists a page of pending requests with a chat owner or admin's user access
    /// token and the `im:chat.membership_application:read` scope. Use
    /// [`ListChatJoinRequestsRespData::next_page_token`] to advance.
    /// The service applies the page size limit.
    pub async fn list(
        &self,
        query: &ListChatJoinRequestsQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListChatJoinRequestsResp, LarkError> {
        require_user_token(option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/chats/:chat_id/membership_applications",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("chat_id", query.chat_id.as_str())
        .query("member_id_type", query.member_id_type)
        .page_query(query.page)
        .send_response::<ListChatJoinRequestsRespData, ListChatJoinRequestsResp>()
        .await
    }

    /// Approves or rejects a batch with a chat owner or admin's user access token
    /// and the `im:chat.membership_application:write` scope. Use the applicants'
    /// member IDs and the same `member_id_type` used to list them.
    ///
    /// The service applies the batch size limit. A successful response can
    /// contain failed decisions. Inspect each result.
    /// The SDK sends the batch once. If the outcome is ambiguous, refresh the
    /// pending requests with [`Self::list`] before deciding what to retry.
    pub async fn handle(
        &self,
        chat_id: &ChatId,
        member_id_type: Option<&str>,
        items: &[ChatJoinRequestDecision<'_>],
        option: &RequestOption,
    ) -> Result<HandleChatJoinRequestsResp, LarkError> {
        require_user_token(option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v1/chats/:chat_id/membership_applications/handle",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("chat_id", chat_id.as_str())
        .query("member_id_type", member_id_type)
        .json_body(&HandleChatJoinRequestsBody { items })?
        .without_replay()
        .send_response::<HandleChatJoinRequestsRespData, HandleChatJoinRequestsResp>()
        .await
    }
}

fn require_user_token(option: &RequestOption) -> Result<(), LarkError> {
    if option
        .user_access_token
        .as_deref()
        .is_none_or(|token| token.trim().is_empty())
    {
        return Err(LarkError::missing(
            "user_access_token",
            "IM chat join requests require a user access token",
        ));
    }
    Ok(())
}
