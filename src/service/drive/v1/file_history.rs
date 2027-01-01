use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};

use super::FileResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    DownloadResp, EmptyResp, RestRequest, validate_path_id, validate_user_or_tenant,
    validate_user_or_tenant_json,
};
use crate::transport::SensitiveResource;

/// One page of tagged snapshots for an uploaded Drive file.
#[derive(Debug, Clone, Copy)]
#[must_use]
pub struct FileHistoryQuery<'a> {
    file_token: &'a str,
    page_size: i32,
    last_edit_time: Option<&'a str>,
}

impl<'a> FileHistoryQuery<'a> {
    /// Start at the first page with up to 20 entries.
    pub fn new(file_token: &'a str) -> Self {
        Self {
            file_token,
            page_size: 20,
            last_edit_time: None,
        }
    }

    /// Request 1–200 history entries.
    pub fn page_size(mut self, size: i32) -> Self {
        self.page_size = size;
        self
    }

    /// Resume with the previous page's [cursor](FileHistoryRespData::next_cursor).
    pub fn last_edit_time(mut self, cursor: &'a str) -> Self {
        self.last_edit_time = Some(cursor);
        self
    }
}

// Preserve long decimal identifiers without a floating-point conversion.
pub(super) fn decimal_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Decimal {
        Text(String),
        Number(u64),
    }
    Ok(Option::<Decimal>::deserialize(d)?.map(|value| match value {
        Decimal::Text(text) => text,
        Decimal::Number(number) => number.to_string(),
    }))
}

/// A snapshot or change in an uploaded file's history.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FileHistoryItem {
    /// Version identifier for downloading, restoring or deleting this snapshot.
    #[serde(default, deserialize_with = "decimal_string")]
    pub version: Option<String>,
    /// File name at the time of this change.
    pub name: Option<String>,
    /// Server edit timestamp, also used for pagination.
    #[serde(default, deserialize_with = "decimal_string")]
    pub edit_time: Option<String>,
    /// ID of the user who made the change.
    pub edit_user_id: Option<String>,
    /// Size in bytes as a decimal string.
    #[serde(default, deserialize_with = "decimal_string")]
    pub size: Option<String>,
    /// Action code, including upload (1), rename (2), deletion (3) and restore (4).
    #[serde(rename = "type")]
    pub type_: Option<i64>,
    /// Whether this version has been deleted.
    pub is_deleted: Option<bool>,
    /// Display sequence number. Use `version` to select a snapshot.
    pub tag: Option<i64>,
}

/// A history page in server order, including deleted versions.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FileHistoryRespData {
    /// All entries returned by the server.
    pub items: Option<Vec<FileHistoryItem>>,
    /// Whether the server reports more history.
    pub has_more: Option<bool>,
}

fn valid_decimal(value: &str) -> bool {
    (1..=19).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit())
}

fn validate_version(version: &str) -> Result<(), LarkError> {
    if !valid_decimal(version) {
        return Err(LarkError::invalid(
            "version",
            "version must contain 1–19 digits",
        ));
    }
    Ok(())
}

#[derive(Serialize)]
struct VersionBody<'a> {
    version: &'a str,
}

impl FileHistoryRespData {
    /// Return the last entry's edit time if more history is available.
    /// A missing or unusable final timestamp yields no cursor.
    pub fn next_cursor(&self) -> Option<&str> {
        if self.has_more != Some(true) {
            return None;
        }
        self.items
            .as_ref()?
            .last()?
            .edit_time
            .as_deref()
            .filter(|s| valid_decimal(s))
    }
}

impl_resp!(FileHistoryResp, FileHistoryRespData);

impl FileResource<'_> {
    /// Read one page of tagged file history with a user or tenant token and
    /// `drive:file:download`. Follow [FileHistoryRespData::next_cursor] explicitly.
    pub async fn history(
        &self,
        query: &FileHistoryQuery<'_>,
        option: &RequestOption,
    ) -> Result<FileHistoryResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("file_token", query.file_token)?;
        if !(1..=200).contains(&query.page_size) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 200",
            ));
        }
        if query.last_edit_time.is_some_and(|s| !valid_decimal(s)) {
            return Err(LarkError::invalid(
                "last_edit_time",
                "last_edit_time must contain 1–19 digits",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/drive/v1/files/:file_token/history",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("file_token", query.file_token)
        .query("only_tag", true)
        .query("page_size", query.page_size)
        .query("last_edit_time", query.last_edit_time)
        .send_response::<FileHistoryRespData, FileHistoryResp>()
        .await
    }

    /// Download one version with a user or tenant token and `drive:file:download`.
    /// Pass the 1–19 digit `version` from history. The response is buffered in
    /// memory. Use [FileResource::download] for the latest file.
    pub async fn download_version(
        &self,
        file_token: &str,
        version: &str,
        option: &RequestOption,
    ) -> Result<DownloadResp, LarkError> {
        validate_user_or_tenant(self.config, option)?;
        validate_version(version)?;
        let download = self
            .download_file(file_token, Some(version), option)
            .await?;
        // A successful JSON file may itself look like a platform error.
        let response = &download.api_resp;
        if let Err(status) = response.check_status() {
            return Err(response
                .decode_json_for::<IgnoredAny>(Some(SensitiveResource::DriveDownload))
                .err()
                .unwrap_or(status));
        }
        Ok(download)
    }

    /// Restore the current file to a snapshot using a user or tenant token
    /// with `drive:file:upload`. Pass the exact [FileHistoryItem::version].
    /// The write is sent once. After a timeout, check history before retrying.
    pub async fn revert_version(
        &self,
        file_token: &str,
        version: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.change_version(
            "/open-apis/drive/v1/files/:file_token/revert",
            file_token,
            version,
            option,
        )
        .await
    }

    /// Permanently delete one historical snapshot using a user or tenant token
    /// with `drive:file:upload`. Pass the exact [FileHistoryItem::version].
    /// The write is sent once, without a preliminary lookup or confirmation.
    pub async fn delete_version(
        &self,
        file_token: &str,
        version: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.change_version(
            "/open-apis/drive/v1/files/:file_token/version_del",
            file_token,
            version,
            option,
        )
        .await
    }

    async fn change_version(
        &self,
        path: &'static str,
        file_token: &str,
        version: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("file_token", file_token)?;
        validate_version(version)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("file_token", file_token)
        .json_body(&VersionBody { version })?
        .without_replay()
        .send_empty()
        .await
    }
}
