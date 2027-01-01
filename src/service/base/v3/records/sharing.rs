//! Record attachments and access through shared record and form tokens.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use super::super::FormResource;
use super::{
    RecordFields, RecordResource, record_request, validate_count, validate_fields, with_app_id,
};
use crate::{JsonValue, LarkError, RequestOption};

const MAX_ATTACHMENT_RECORDS: usize = 10;
const MAX_CELL_FILES: usize = 50;

/// One existing Drive media token to append. The SDK never uploads a file implicitly.
#[derive(Debug, Clone, Serialize)]
pub struct AttachmentToAppend {
    file_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_height: Option<u32>,
}

impl AttachmentToAppend {
    pub fn new(file_token: impl Into<String>) -> Self {
        Self {
            file_token: file_token.into(),
            image_width: None,
            image_height: None,
        }
    }

    pub fn image_size(mut self, width: u32, height: u32) -> Self {
        self.image_width = Some(width);
        self.image_height = Some(height);
        self
    }
}

/// The record ID and resolved attachment field ID of a single cell.
#[derive(Debug, Clone, Copy)]
pub struct AttachmentCell<'a> {
    pub record_id: &'a str,
    pub field_id: &'a str,
}

#[derive(Serialize)]
struct CellChange<'a, T> {
    attachments: BTreeMap<&'a str, BTreeMap<&'a str, &'a [T]>>,
}

#[derive(Serialize)]
struct Removal<'a> {
    file_token: &'a str,
}

impl<'a> AttachmentCell<'a> {
    pub fn new(record_id: &'a str, field_id: &'a str) -> Self {
        Self {
            record_id,
            field_id,
        }
    }

    fn body<T>(self, files: &'a [T]) -> Result<CellChange<'a, T>, LarkError> {
        let suffix = self.field_id.strip_prefix("fld").unwrap_or_default();
        if self.record_id.trim().is_empty()
            || self.record_id.trim() != self.record_id
            || suffix.is_empty()
            || suffix.contains(char::is_whitespace)
        {
            return Err(LarkError::missing(
                "attachment",
                "expected a record ID and an attachment field ID",
            ));
        }
        Ok(CellChange {
            attachments: BTreeMap::from([(
                self.record_id,
                BTreeMap::from([(self.field_id, files)]),
            )]),
        })
    }
}

fn validate_ids<'a>(
    name: &'static str,
    ids: impl ExactSizeIterator<Item = &'a str>,
    max: usize,
) -> Result<(), LarkError> {
    validate_count(name, ids.len(), max)?;
    let mut seen = HashSet::with_capacity(ids.len());
    for id in ids {
        if id.trim().is_empty() || id.trim() != id || !seen.insert(id) {
            return Err(LarkError::invalid(
                name,
                format!("expected distinct, nonblank {name} without surrounding whitespace"),
            ));
        }
    }
    Ok(())
}

/// File metadata. Use `extra_info` as the Drive download's `extra` parameter when present.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RecordAttachment {
    pub file_token: Option<String>,
    pub name: Option<String>,
    pub mime_type: Option<String>,
    pub size: Option<JsonValue>,
    pub extra_info: Option<String>,
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

/// Record ID → field ID → files in service order. An empty list represents an empty cell.
pub type AttachmentsByRecord = BTreeMap<String, BTreeMap<String, Vec<RecordAttachment>>>;

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RecordAttachments {
    pub attachments: Option<AttachmentsByRecord>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RecordShareMeta {
    pub record_share_token: Option<String>,
    pub base_token: Option<String>,
    pub table_id: Option<String>,
    pub record_id: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

impl_resp!(GetAttachmentsResp, RecordAttachments);
impl_resp!(AppendAttachmentsResp, RecordAttachments);
impl_resp!(RemoveAttachmentsResp, RecordAttachments);
impl_resp!(GetRecordShareMetaResp, RecordShareMeta);

impl RecordResource<'_> {
    /// Read metadata for 1–10 record IDs in one retryable POST.
    pub async fn get_attachments(
        &self,
        base_token: &str,
        table_id: &str,
        record_ids: &[&str],
        option: &RequestOption,
    ) -> Result<GetAttachmentsResp, LarkError> {
        validate_ids(
            "record IDs",
            record_ids.iter().copied(),
            MAX_ATTACHMENT_RECORDS,
        )?;
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/get_attachments",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .json_body(&serde_json::json!({"record_id_list":record_ids}))?
        .send_response::<RecordAttachments, GetAttachmentsResp>()
        .await
    }

    /// Append 1–50 already uploaded files to one cell in order.
    pub async fn append_attachments(
        &self,
        base_token: &str,
        table_id: &str,
        cell: AttachmentCell<'_>,
        files: &[AttachmentToAppend],
        option: &RequestOption,
    ) -> Result<AppendAttachmentsResp, LarkError> {
        validate_ids(
            "file tokens",
            files.iter().map(|f| f.file_token.as_str()),
            MAX_CELL_FILES,
        )?;
        if files
            .iter()
            .any(|f| f.image_width == Some(0) || f.image_height == Some(0))
        {
            return Err(LarkError::out_of_range(
                "image_dimensions",
                "expected positive image dimensions",
            ));
        }
        let body = cell.body(files)?;
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/append_attachments",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(&body)?
        .send_response::<RecordAttachments, AppendAttachmentsResp>()
        .await
    }

    /// Remove 1–50 files from one cell by token. No Drive files are deleted by the SDK.
    pub async fn remove_attachments(
        &self,
        base_token: &str,
        table_id: &str,
        cell: AttachmentCell<'_>,
        file_tokens: &[&str],
        option: &RequestOption,
    ) -> Result<RemoveAttachmentsResp, LarkError> {
        validate_ids("file tokens", file_tokens.iter().copied(), MAX_CELL_FILES)?;
        let files: Vec<_> = file_tokens
            .iter()
            .map(|&file_token| Removal { file_token })
            .collect();
        let body = cell.body(&files)?;
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/remove_attachments",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(&body)?
        .send_response::<RecordAttachments, RemoveAttachmentsResp>()
        .await
    }

    /// Resolve a record share token without fetching the record or inspecting a URL.
    pub async fn get_share_meta(
        &self,
        record_share_token: &str,
        option: &RequestOption,
    ) -> Result<GetRecordShareMetaResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/record_share/:record_share_token/meta",
            &[("record_share_token", record_share_token)],
            &option,
        )?
        .send_response::<RecordShareMeta, GetRecordShareMetaResp>()
        .await
    }
}

/// The question title is the key for its answer in a form submission.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SharedFormQuestion {
    pub id: Option<String>,
    pub title: Option<String>,
    #[serde(rename = "type")]
    pub question_type: Option<String>,
    pub required: Option<bool>,
    pub filter: Option<JsonValue>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SharedFormDetail {
    pub base_token: Option<String>,
    pub questions: Option<Vec<SharedFormQuestion>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FormSubmission {
    pub record_id: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

impl_resp!(GetSharedFormResp, SharedFormDetail);
impl_resp!(SubmitSharedFormResp, FormSubmission);

fn validate_share_token(token: &str) -> Result<(), LarkError> {
    if token.trim().is_empty() {
        return Err(LarkError::missing(
            "share_token",
            "a form share token is required",
        ));
    }
    Ok(())
}

impl FormResource<'_> {
    /// Read questions and visibility filters with a form share token.
    pub async fn get_by_share_token(
        &self,
        share_token: &str,
        option: &RequestOption,
    ) -> Result<GetSharedFormResp, LarkError> {
        validate_share_token(share_token)?;
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/tables/forms/detail",
            &[],
            &option,
        )?
        .json_body(&serde_json::json!({"share_token":share_token}))?
        .send_response::<SharedFormDetail, GetSharedFormResp>()
        .await
    }

    /// Submit answers once. Use visible question titles as keys and upload any files separately.
    pub async fn submit(
        &self,
        share_token: &str,
        content: &RecordFields,
        option: &RequestOption,
    ) -> Result<SubmitSharedFormResp, LarkError> {
        #[derive(Serialize)]
        struct Answers<'a> {
            share_token: &'a str,
            content: &'a RecordFields,
        }
        validate_share_token(share_token)?;
        validate_fields(content)?;
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/tables/forms/submit",
            &[],
            &option,
        )?
        .without_replay()
        .json_body(&Answers {
            share_token,
            content,
        })?
        .send_response::<FormSubmission, SubmitSharedFormResp>()
        .await
    }
}
