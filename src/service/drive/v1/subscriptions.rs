use super::{FileCommentReplyResource, ReplyContent, ReplyExtra, V1};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};

/// Request body for create file comment reply.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CreateFileCommentReplyReqBody {
    /// Content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<ReplyContent>,
    /// Extra.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<String>,
}
redacted_debug!(CreateFileCommentReplyReqBody);

/// Response data for create file comment reply.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateFileCommentReplyRespData {
    /// Content.
    #[serde(default)]
    pub content: Option<ReplyContent>,
    /// Reply ID.
    #[serde(default)]
    pub reply_id: Option<String>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Create time.
    #[serde(default)]
    pub create_time: Option<i64>,
    /// Update time.
    #[serde(default)]
    pub update_time: Option<i64>,
    /// Extra.
    #[serde(default)]
    pub extra: Option<ReplyExtra>,
    /// Reactions.
    #[serde(default)]
    pub reactions: Option<Vec<FileCommentV2BatchQueryReactionData>>,
}
redacted_debug!(CreateFileCommentReplyRespData);

/// File comment v2 batch query reaction data.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct FileCommentV2BatchQueryReactionData {
    /// Reaction key.
    #[serde(default)]
    pub reaction_key: Option<String>,
    /// Count.
    #[serde(default)]
    pub count: Option<i64>,
    /// Ahead users.
    #[serde(default)]
    pub ahead_users: Option<Vec<String>>,
}
redacted_debug!(FileCommentV2BatchQueryReactionData);

/// Response data for subscription status user.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct SubscriptionStatusUserRespData {
    /// Data.
    #[serde(default)]
    pub data: Option<String>,
}
redacted_debug!(SubscriptionStatusUserRespData);

/// Request body for subscription user.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct SubscriptionUserReqBody {
    /// Event type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_type: Option<String>,
}
redacted_debug!(SubscriptionUserReqBody);

/// Query parameters for `file_comment_reply.create`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct CreateFileCommentReplyQuery {
    /// File type.
    pub file_type: Option<String>,
    /// User ID type.
    pub user_id_type: Option<String>,
}
redacted_debug!(CreateFileCommentReplyQuery);
impl_resp!(
    CreateFileCommentReplyResp,
    CreateFileCommentReplyRespData,
    redacted
);
impl_resp!(
    SubscriptionStatusUserResp,
    SubscriptionStatusUserRespData,
    redacted
);

/// Operations for user.
pub struct UserResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V1<'a> {
    /// Access user operations.
    pub fn user(&self) -> UserResource<'a> {
        UserResource {
            config: self.export_task.config,
        }
    }
}

impl FileCommentReplyResource<'_> {
    /// POST `/open-apis/drive/v1/files/:file_token/comments/:comment_id/replies`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        file_token: &str,
        comment_id: &str,
        query: &CreateFileCommentReplyQuery,
        body: &CreateFileCommentReplyReqBody,
        option: &RequestOption,
    ) -> Result<CreateFileCommentReplyResp, LarkError> {
        validate_path_id("file_token", file_token)?;
        validate_path_id("comment_id", comment_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/drive/v1/files/:file_token/comments/:comment_id/replies",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("file_token", file_token)
        .path_param("comment_id", comment_id)
        .query("file_type", query.file_type.as_deref())
        .query("user_id_type", query.user_id_type.as_deref())
        .without_replay()
        .json_body(body)?
        .send_response::<CreateFileCommentReplyRespData, CreateFileCommentReplyResp>()
        .await
    }
}

impl UserResource<'_> {
    /// DELETE `/open-apis/drive/v1/user/remove_subscription`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn unsubscribe(
        &self,
        event_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/drive/v1/user/remove_subscription",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("event_type", event_type)
        .without_replay()
        .send_empty()
        .await
    }

    /// POST `/open-apis/drive/v1/user/subscription`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn subscribe(
        &self,
        body: &SubscriptionUserReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/drive/v1/user/subscription",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// GET `/open-apis/drive/v1/user/subscription_status`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn subscription_status(
        &self,
        event_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<SubscriptionStatusUserResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/drive/v1/user/subscription_status",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("event_type", event_type)
        .retry_same_request()
        .send_response::<SubscriptionStatusUserRespData, SubscriptionStatusUserResp>()
        .await
    }
}
