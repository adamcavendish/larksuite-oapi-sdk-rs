//! Multipart uploads for Agent message content.

use serde::Deserialize;

use super::FileResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::{FormDataBuilder, RequestOption};
use crate::service::common::{RestRequest, validate_user_json};

const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
const MAX_FILE_BYTES: usize = 100 * 1024 * 1024;

/// One Agent upload. The UUID and optional filename are separate form fields.
#[must_use]
pub struct CreateFileReqBody {
    uuid: String,
    part_filename: String,
    data: Vec<u8>,
    filename: Option<String>,
}
redacted_debug!(CreateFileReqBody);

impl CreateFileReqBody {
    /// Supply a distinct UUID per logical upload, a bare filename and nonempty bytes.
    pub fn new(uuid: impl Into<String>, part_filename: impl Into<String>, data: Vec<u8>) -> Self {
        Self {
            uuid: uuid.into(),
            part_filename: part_filename.into(),
            data,
            filename: None,
        }
    }

    /// Send a separate filename override, preserving the original file part name.
    /// An explicit empty string is sent as an empty field.
    pub fn filename(mut self, filename: impl Into<String>) -> Self {
        self.filename = Some(filename.into());
        self
    }
}

/// Metadata returned by Agent. Use the URI in a message content block.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateFileRespData {
    /// Opaque file reference, not a download URL.
    pub uri: Option<String>,
    /// Filename including the extension.
    pub filename: Option<String>,
    /// MIME type detected by the service.
    pub content_type: Option<String>,
    /// Service-defined category, such as image, file, audio or video.
    pub category: Option<String>,
    /// Size in bytes.
    pub size: Option<u64>,
    /// Content fingerprint, when provided by the service.
    pub sha256: Option<String>,
    /// ISO 8601 creation timestamp in UTC.
    pub created_at: Option<String>,
}
redacted_debug!(CreateFileRespData);
impl_resp!(CreateFileResp, CreateFileRespData, redacted);

fn validate_file(part: &str, filename: Option<&str>, size: usize) -> Result<(), LarkError> {
    let name = filename.filter(|name| !name.is_empty()).unwrap_or(part);
    if part.trim().is_empty()
        || matches!(part, "." | "..")
        || part.contains('"')
        || [part, name]
            .iter()
            .any(|s| s.contains(['/', '\\']) || s.contains(char::is_control))
    {
        return Err(LarkError::IllegalParam("expected a bare filename".into()));
    }
    let Some((_, extension)) = name
        .rsplit_once('.')
        .filter(|(stem, ext)| !stem.trim().is_empty() && !ext.trim().is_empty())
    else {
        return Err(LarkError::IllegalParam(
            "a filename extension is required".into(),
        ));
    };
    if size == 0 || size > MAX_FILE_BYTES {
        return Err(LarkError::IllegalParam(
            "expected a nonempty file up to 100 MiB".into(),
        ));
    }
    if size > MAX_IMAGE_BYTES
        && ["png", "jpg", "jpeg", "webp", "gif"]
            .iter()
            .any(|ext| extension.eq_ignore_ascii_case(ext))
    {
        return Err(LarkError::IllegalParam("image exceeds 20 MiB".into()));
    }
    Ok(())
}

impl FileResource<'_> {
    /// Upload once with a user token and the `doubao:file:write` scope.
    ///
    /// Images may be up to 20 MiB and other files up to 100 MiB. The platform
    /// determines the final type. Reuse the UUID and bytes if retrying manually.
    pub async fn create(
        &self,
        body: CreateFileReqBody,
        option: &RequestOption,
    ) -> Result<CreateFileResp, LarkError> {
        validate_user_json(self.config, option)?;
        if body.uuid.trim().is_empty() {
            return Err(LarkError::IllegalParam(
                "a nonblank uuid is required".into(),
            ));
        }
        validate_file(
            &body.part_filename,
            body.filename.as_deref(),
            body.data.len(),
        )?;
        let mut form = FormDataBuilder::new().field("uuid", body.uuid);
        if let Some(name) = body.filename {
            form = form.field("filename", name);
        }
        let fields = form
            .file("file", body.part_filename, body.data, None::<String>)
            .build();
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/agent/v1/files",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .file_upload()
        .form_body(fields)
        .send_response::<CreateFileRespData, CreateFileResp>()
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_limits_use_the_effective_filename_and_include_the_upper_bound() {
        for name in ["a.PNG", "b.jpg", "c.JpEg", "d.webp", "e.gif"] {
            assert!(validate_file(name, None, MAX_IMAGE_BYTES).is_ok());
            assert!(validate_file(name, Some(""), MAX_IMAGE_BYTES + 1).is_err());
            assert!(validate_file("unknown-file", Some(name), MAX_IMAGE_BYTES + 1).is_err());
        }
        assert!(validate_file("a.txt", None, MAX_FILE_BYTES).is_ok());
        assert!(validate_file("a.txt", None, MAX_FILE_BYTES + 1).is_err());
    }
}
