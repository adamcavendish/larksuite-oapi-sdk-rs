use super::V2;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};

/// Request body for update reaction comment reaction.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct UpdateReactionCommentReactionReqBody {
    /// Action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    /// Reply ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_id: Option<String>,
    /// Reaction type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction_type: Option<String>,
    /// Notify.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify: Option<bool>,
}
redacted_debug!(UpdateReactionCommentReactionReqBody);

/// Operations for comment reaction.
pub struct CommentReactionResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V2<'a> {
    /// Access comment reaction operations.
    pub fn comment_reaction(&self) -> CommentReactionResource<'a> {
        CommentReactionResource {
            config: self.file.config,
        }
    }
}

impl CommentReactionResource<'_> {
    /// POST `/open-apis/drive/v2/files/:file_token/comments/reaction`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn update_reaction(
        &self,
        file_token: &str,
        file_type: Option<&str>,
        body: &UpdateReactionCommentReactionReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_path_id("file_token", file_token)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/drive/v2/files/:file_token/comments/reaction",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("file_token", file_token)
        .query("file_type", file_type)
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }
}
