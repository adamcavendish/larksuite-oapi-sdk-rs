use serde::{Deserialize, Serialize};

use super::{FileCommentResource, FileResource};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    EmptyResp, RestRequest, validate_path_id, validate_user_or_tenant_json,
};

#[derive(Serialize)]
struct TitleBody<'a> {
    new_title: &'a str,
}

impl FileResource<'_> {
    /// Set a file's title using a user or tenant token with write access.
    /// Supply the complete title, including any file extension to keep.
    /// The SDK rejects blank titles and sends the PATCH once without first
    /// fetching metadata. After a timeout, check the title before resubmitting.
    pub async fn update_title(
        &self,
        file_token: &str,
        file_type: &str,
        new_title: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("file_token", file_token)?;
        if file_type.trim().is_empty() || new_title.trim().is_empty() {
            return Err(LarkError::missing(
                "new_title",
                "file_type and new_title are required",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/drive/v1/files/:file_token",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("file_token", file_token)
        .query("type", file_type)
        .json_body(&TitleBody { new_title })?
        .without_replay()
        .send_empty()
        .await
    }
}

/// One element in the first reply. Text is sent as supplied.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum CommentElement<'a> {
    Text {
        text: &'a str,
    },
    MentionUser {
        mention_user: &'a str,
    },
    /// An HTTP(S) URL of at most 2,000 Unicode scalar values.
    Link {
        link: &'a str,
    },
}

/// An anchor inside a document, sheet, slide, Base record or file.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct CommentAnchor<'a> {
    pub block_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_file_token: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_file_type: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet_row: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet_col: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slide_block_type: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_record_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_view_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_page_num: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_extra: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_anchor_id: Option<&'a str>,
}

impl<'a> CommentAnchor<'a> {
    pub fn new(block_id: &'a str) -> Self {
        Self {
            block_id,
            parent_file_token: None,
            parent_file_type: None,
            sheet_row: None,
            sheet_col: None,
            slide_block_type: None,
            base_record_id: None,
            base_view_id: None,
            file_page_num: None,
            file_extra: None,
            content_anchor_id: None,
        }
    }

    /// Both row and column are zero-based.
    pub fn sheet_cell(sheet_id: &'a str, row: u32, column: u32) -> Self {
        Self {
            sheet_row: Some(row),
            sheet_col: Some(column),
            ..Self::new(sheet_id)
        }
    }

    pub fn base_record(table_id: &'a str, record_id: &'a str, view_id: &'a str) -> Self {
        Self {
            base_record_id: Some(record_id),
            base_view_id: Some(view_id),
            ..Self::new(table_id)
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct CreateFileCommentV2ReqBody<'a> {
    pub file_type: &'a str,
    pub reply_elements: &'a [CommentElement<'a>],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<CommentAnchor<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<&'a str>,
}

impl<'a> CreateFileCommentV2ReqBody<'a> {
    pub fn new(file_type: &'a str, reply_elements: &'a [CommentElement<'a>]) -> Self {
        Self {
            file_type,
            reply_elements,
            anchor: None,
            extra: None,
        }
    }

    pub fn anchor(mut self, anchor: CommentAnchor<'a>) -> Self {
        self.anchor = Some(anchor);
        self
    }

    /// Opaque extra information, already encoded as a string.
    pub fn extra(mut self, value: &'a str) -> Self {
        self.extra = Some(value);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.file_type.trim().is_empty() || self.reply_elements.is_empty() {
            return Err(LarkError::missing(
                "reply_elements",
                "file_type and reply_elements are required",
            ));
        }
        if let Some(anchor) = &self.anchor {
            if anchor.block_id.trim().is_empty() {
                return Err(LarkError::missing_parameter("anchor.block_id"));
            }
            if anchor.sheet_row.is_some() != anchor.sheet_col.is_some()
                || anchor.sheet_col.is_some_and(|col| col > 100_000)
            {
                return Err(LarkError::invalid(
                    "coordinates",
                    "invalid sheet coordinates",
                ));
            }
        }
        let mut characters = 0;
        for element in self.reply_elements {
            let valid = match element {
                CommentElement::Text { text } => {
                    characters += text.chars().count();
                    !text.trim().is_empty()
                }
                CommentElement::MentionUser { mention_user } => !mention_user.trim().is_empty(),
                CommentElement::Link { link } => {
                    link.chars().count() <= 2_000
                        && url::Url::parse(link).is_ok_and(|url| {
                            matches!(url.scheme(), "http" | "https") && url.has_host()
                        })
                }
            };
            if !valid {
                return Err(LarkError::invalid(
                    "reply_elements",
                    "invalid comment element",
                ));
            }
        }
        if characters > 10_000 {
            return Err(LarkError::out_of_range(
                "text",
                "combined comment text exceeds 10000 characters",
            ));
        }
        Ok(())
    }
}

/// Preserve either the documented ISO 8601 string or a numeric timestamp.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum CommentCreationTime {
    String(String),
    Integer(i64),
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateFileCommentV2RespData {
    pub comment_id: Option<String>,
    pub reply_id: Option<String>,
    pub created_at: Option<CommentCreationTime>,
    /// Alternate timestamp returned by some versions of the service.
    pub create_time: Option<CommentCreationTime>,
    pub idempotency_key: Option<String>,
}

impl CreateFileCommentV2RespData {
    /// Prefer the current timestamp field when a response contains both.
    pub fn creation_time(&self) -> Option<&CommentCreationTime> {
        self.created_at.as_ref().or(self.create_time.as_ref())
    }
}

impl_resp!(CreateFileCommentV2Resp, CreateFileCommentV2RespData);

impl FileCommentResource<'_> {
    /// Create a document-wide or anchored comment with a user or tenant
    /// token and `docs:document.comment:create` or `docs:document.comment:write_only`.
    /// The SDK sends this write once. A returned idempotency key does not
    /// authorize replay. Check the document before retrying an uncertain write.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::drive::{
    ///     CommentAnchor, CommentElement, CreateFileCommentV2ReqBody,
    /// };
    /// # async fn example(client: &LarkClient, token: &str, option: &RequestOption) -> Result<(), LarkError> {
    /// let content = [
    ///     CommentElement::MentionUser { mention_user: "ou_reviewer" },
    ///     CommentElement::Text { text: " Please check this total." },
    /// ];
    /// let comment = CreateFileCommentV2ReqBody::new("sheet", &content)
    ///     .anchor(CommentAnchor::sheet_cell("sheet_id", 0, 2));
    /// let result = client.drive().file_comment.create_v2(token, &comment, option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn create_v2(
        &self,
        file_token: &str,
        body: &CreateFileCommentV2ReqBody<'_>,
        option: &RequestOption,
    ) -> Result<CreateFileCommentV2Resp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("file_token", file_token)?;
        body.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/drive/v1/files/:file_token/new_comments",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("file_token", file_token)
        .json_body(body)?
        .without_replay()
        .send_response::<CreateFileCommentV2RespData, CreateFileCommentV2Resp>()
        .await
    }
}
