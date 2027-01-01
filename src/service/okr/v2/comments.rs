use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use super::{OkrPage, V2};
use crate::JsonValue;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    EmptyResp, PageQuery, RestRequest, validate_user_json, validate_user_or_tenant_json,
};

/// The OKR entity that owns a comment. IDs are positive signed 64-bit decimals.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum CommentTarget<'a> {
    /// An OKR cycle.
    Cycle(&'a str),
    /// A progress update.
    Progress(&'a str),
    /// An objective.
    Objective(&'a str),
    /// A key result.
    KeyResult(&'a str),
}

#[derive(Serialize)]
struct Target<'a> {
    target_type: &'static str,
    target_id: &'a str,
}

impl<'a> CommentTarget<'a> {
    fn checked(self) -> Result<Target<'a>, LarkError> {
        let (target_type, target_id) = match self {
            Self::Cycle(id) => ("cycle", id),
            Self::Progress(id) => ("progress", id),
            Self::Objective(id) => ("objective", id),
            Self::KeyResult(id) => ("key_result", id),
        };
        validate_id(target_id)?;
        Ok(Target {
            target_type,
            target_id,
        })
    }
}

fn validate_id(id: &str) -> Result<(), LarkError> {
    if !id.bytes().all(|b| b.is_ascii_digit()) || !id.parse::<i64>().is_ok_and(|n| n > 0) {
        return Err(LarkError::invalid(
            "okr_id",
            "expected a positive 64-bit OKR ID",
        ));
    }
    Ok(())
}

/// Where to attach a new comment. Replies and new selections are exclusive.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum CommentAnchor<'a> {
    /// Start a discussion on a cycle or progress update.
    Entity,
    /// Start a thread on selected objective or key result text.
    SelectedText(&'a str),
    /// Select the whole objective or key result using the wildcard convention.
    SelectAll,
    /// Reply to an entity comment or join an existing selection thread by comment ID.
    ReplyTo(&'a str),
}

/// Content for creating or editing a comment.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum CommentContent<'a> {
    /// One plain paragraph. Whitespace inside the supplied text is preserved.
    Text(&'a str),
    /// An OKR ContentBlock object with a nonempty `blocks` array.
    RichText(&'a JsonValue),
}

impl<'a> CommentContent<'a> {
    fn block(self) -> Result<Cow<'a, JsonValue>, LarkError> {
        match self {
            Self::Text(text) if !text.trim().is_empty() => Ok(Cow::Owned(
                serde_json::json!({
                    "blocks": [{
                        "block_element_type": "paragraph",
                        "paragraph": {"elements": [{
                            "paragraph_element_type": "textRun", "text_run": {"text": text}
                        }]}
                    }]
                })
                .into(),
            )),
            Self::RichText(value)
                if value["blocks"].as_array().is_some_and(|blocks| {
                    !blocks.is_empty() && blocks.iter().all(|block| block.is_object())
                }) =>
            {
                Ok(Cow::Borrowed(value))
            }
            _ => Err(LarkError::missing(
                "content",
                "expected nonblank text or OKR content blocks",
            )),
        }
    }
}

// The CLI counts Unicode scalars in text runs and in each " @{user_id} "
// mention. Document links and galleries do not contribute to the wildcard.
fn wildcard(content: &JsonValue) -> Result<String, LarkError> {
    let mut length = 0;
    for block in content["blocks"].as_array().into_iter().flatten() {
        for element in block["paragraph"]["elements"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if let Some(text) = element["text_run"]["text"].as_str() {
                length += text.chars().count();
            } else if let Some(user) = element["mention"]["user_id"].as_str() {
                length += user.chars().count() + 5;
            }
        }
    }
    if length == 0 {
        return Err(LarkError::missing(
            "selection",
            "select-all requires text or a mention",
        ));
    }
    Ok("*".repeat(length))
}

#[derive(Serialize)]
struct CreateBody<'a> {
    target: Target<'a>,
    content: &'a JsonValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    selected_text: Option<Cow<'a, str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ref_comment_id: Option<&'a str>,
}

#[derive(Serialize)]
struct PatchBody<'a> {
    content: &'a JsonValue,
}

/// User identifier format for comment requests and responses.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub enum CommentUserIdType {
    /// Application-specific open ID (default).
    #[default]
    OpenId,
    /// Union ID.
    UnionId,
    /// Tenant user ID.
    UserId,
    /// User key.
    UserKey,
}

impl CommentUserIdType {
    fn as_str(self) -> &'static str {
        match self {
            Self::OpenId => "open_id",
            Self::UnionId => "union_id",
            Self::UserId => "user_id",
            Self::UserKey => "user_key",
        }
    }
}

/// Entity returned with a comment, including unknown server types.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CommentTargetData {
    /// Server target type.
    pub target_type: Option<String>,
    /// Entity ID.
    pub target_id: Option<String>,
}

/// A text selection shared by a thread.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CommentSelection {
    /// Selection ID shared by the comments in this thread.
    pub id: Option<String>,
    /// Selected text, if available.
    pub selected_text: Option<String>,
}

/// An OKR comment as returned by the service.
#[derive(Debug, Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct Comment {
    /// Comment ID.
    pub id: Option<String>,
    /// Entity owning the comment.
    pub target: Option<CommentTargetData>,
    /// Author in the requested user ID format.
    pub commentator_id: Option<String>,
    /// Server status, including unknown values.
    pub status: Option<String>,
    /// Original creation timestamp.
    pub create_time: Option<String>,
    /// Original update timestamp.
    pub update_time: Option<String>,
    /// Full OKR ContentBlock, including rich text and attachments.
    pub content: Option<JsonValue>,
    /// User who solved the comment.
    pub solver_id: Option<String>,
    /// Original resolution timestamp.
    pub solved_time: Option<String>,
    /// Referenced comment, when the service returns a direct reply link.
    pub ref_comment_id: Option<String>,
    /// Selection identifying a text thread.
    pub selection: Option<CommentSelection>,
}

/// Result of fetching or editing a comment.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CommentData {
    /// The requested or updated comment.
    pub comment: Comment,
}

/// Identifiers returned after creating a comment.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateCommentData {
    /// New comment ID.
    pub comment_id: Option<String>,
    /// Selection ID, when applicable.
    pub selection_id: Option<String>,
}

/// Changes returned when solving or reopening a discussion.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CommentActionData {
    /// All affected comments in server order, including any selection thread.
    pub affected_comments: Option<Vec<Comment>>,
}

impl OkrPage<Comment> {
    /// Return a nonempty cursor only when more comments are available.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|s| self.has_more == Some(true) && !s.is_empty())
    }
}

impl_resp_v2!(ListOkrCommentResp, OkrPage<Comment>);
impl_resp_v2!(GetOkrCommentResp, CommentData);
impl_resp_v2!(CreateOkrCommentResp, CreateCommentData);
impl_resp_v2!(PatchOkrCommentResp, CommentData);
impl_resp_v2!(OkrCommentActionResp, CommentActionData);

/// Read or manage comments on OKR entities.
pub struct OkrCommentResource<'a> {
    config: &'a Config,
    user_id_type: CommentUserIdType,
}

impl<'a> V2<'a> {
    /// Access OKR comments using open IDs by default.
    pub fn comments(&self) -> OkrCommentResource<'a> {
        OkrCommentResource {
            config: self.okr_cycle.config,
            user_id_type: CommentUserIdType::default(),
        }
    }
}

impl OkrCommentResource<'_> {
    /// Choose the user identifier format for this handle. Deletion takes no query.
    #[must_use]
    pub fn user_id_type(mut self, kind: CommentUserIdType) -> Self {
        self.user_id_type = kind;
        self
    }

    /// Read one page with a user or tenant token and `okr:okr.comment.readonly`.
    /// Page size is 1–100, default 100. No threads or related entities are fetched.
    pub async fn list(
        &self,
        target: CommentTarget<'_>,
        page: PageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListOkrCommentResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        let target = target.checked()?;
        let size = page.page_size.unwrap_or(100);
        if !(1..=100).contains(&size) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 100",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/okr/v2/comments",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("target_type", target.target_type)
        .query("target_id", target.target_id)
        .query("page_size", size)
        .query("page_token", page.page_token.filter(|s| !s.is_empty()))
        .query("user_id_type", self.user_id_type.as_str())
        .send_v2_response::<OkrPage<Comment>, ListOkrCommentResp>()
        .await
    }

    /// Get a single comment with a user or tenant token and `okr:okr.comment.readonly`.
    pub async fn get(
        &self,
        comment_id: &str,
        option: &RequestOption,
    ) -> Result<GetOkrCommentResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_id(comment_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/okr/v2/comments/:comment_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("comment_id", comment_id)
        .query("user_id_type", self.user_id_type.as_str())
        .send_v2_response::<CommentData, GetOkrCommentResp>()
        .await
    }

    /// Create or reply once with a user token and `okr:okr.comment.writeonly`.
    /// Objectives and key results require a selection or an existing comment ID.
    pub async fn create(
        &self,
        target: CommentTarget<'_>,
        anchor: CommentAnchor<'_>,
        content: CommentContent<'_>,
        option: &RequestOption,
    ) -> Result<CreateOkrCommentResp, LarkError> {
        validate_user_json(self.config, option)?;
        let entity = matches!(target, CommentTarget::Cycle(_) | CommentTarget::Progress(_));
        let target = target.checked()?;
        let content = content.block()?;
        let (selected_text, ref_comment_id) = match anchor {
            CommentAnchor::Entity if entity => (None, None),
            CommentAnchor::ReplyTo(id) => {
                validate_id(id)?;
                (None, Some(id))
            }
            CommentAnchor::SelectedText(text) if !entity && !text.is_empty() => {
                (Some(Cow::Borrowed(text)), None)
            }
            CommentAnchor::SelectAll if !entity => (Some(Cow::Owned(wildcard(&content)?)), None),
            _ => {
                return Err(LarkError::conflict(
                    "selection",
                    "invalid selection for this OKR target",
                ));
            }
        };
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/okr/v2/comments",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", self.user_id_type.as_str())
        .json_body(&CreateBody {
            target,
            content: &content,
            selected_text,
            ref_comment_id,
        })?
        .without_replay()
        .send_v2_response::<CreateCommentData, CreateOkrCommentResp>()
        .await
    }

    /// Edit only the content, once, with a user token and `okr:okr.comment.writeonly`.
    pub async fn patch(
        &self,
        comment_id: &str,
        content: CommentContent<'_>,
        option: &RequestOption,
    ) -> Result<PatchOkrCommentResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_id(comment_id)?;
        let content = content.block()?;
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/okr/v2/comments/:comment_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("comment_id", comment_id)
        .query("user_id_type", self.user_id_type.as_str())
        .json_body(&PatchBody { content: &content })?
        .without_replay()
        .send_v2_response::<CommentData, PatchOkrCommentResp>()
        .await
    }

    /// Solve a comment or selection thread once with a user token and `okr:okr.comment.writeonly`.
    pub async fn solve(
        &self,
        comment_id: &str,
        option: &RequestOption,
    ) -> Result<OkrCommentActionResp, LarkError> {
        self.action(
            "/open-apis/okr/v2/comments/:comment_id/solve",
            comment_id,
            option,
        )
        .await
    }

    /// Reopen a comment or selection thread once with a user token and `okr:okr.comment.writeonly`.
    pub async fn reopen(
        &self,
        comment_id: &str,
        option: &RequestOption,
    ) -> Result<OkrCommentActionResp, LarkError> {
        self.action(
            "/open-apis/okr/v2/comments/:comment_id/reopen",
            comment_id,
            option,
        )
        .await
    }

    async fn action(
        &self,
        path: &'static str,
        comment_id: &str,
        option: &RequestOption,
    ) -> Result<OkrCommentActionResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_id(comment_id)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .path_param("comment_id", comment_id)
        .query("user_id_type", self.user_id_type.as_str())
        .without_replay()
        .send_v2_response::<CommentActionData, OkrCommentActionResp>()
        .await
    }

    /// Permanently delete one comment with a user token and `okr:okr.comment.delete`.
    /// Sends a single request, even when the comment belongs to a selection thread.
    pub async fn delete(
        &self,
        comment_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_id(comment_id)?;
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/okr/v2/comments/:comment_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("comment_id", comment_id)
        .without_replay()
        .send_empty()
        .await
    }
}
