use serde::{Deserialize, Serialize};

use super::MediaResource;
use super::file_history::decimal_string;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};

/// One preview artifact reported by Drive.
#[derive(Debug, Clone, Deserialize)]
#[serde(from = "CandidateFields")]
#[non_exhaustive]
pub struct PreviewCandidate {
    /// Artifact code for [MediaResource::preview_download], such as `"0"` for PDF.
    pub preview_type: Option<String>,
    /// Platform status code. Unknown values are preserved.
    pub preview_status: Option<String>,
    /// Explanation supplied by Drive, when available.
    pub reason: Option<String>,
}

impl PreviewCandidate {
    /// True only when Drive reports status 0. A download also needs a type code.
    pub fn is_ready(&self) -> bool {
        self.preview_status.as_deref() == Some("0")
    }
}

// The service can return numeric codes alongside textual aliases. Prefer the
// canonical field even when an alias is present in the same response.
#[derive(Deserialize)]
#[serde(untagged)]
enum Code {
    Text(String),
    Signed(i64),
    Unsigned(u64),
}

fn first_code(codes: [Option<Code>; 3]) -> Option<String> {
    codes.into_iter().flatten().find_map(|code| match code {
        Code::Text(s) => (!s.trim().is_empty()).then_some(s),
        Code::Signed(n) => Some(n.to_string()),
        Code::Unsigned(n) => Some(n.to_string()),
    })
}

#[derive(Deserialize)]
struct CandidateFields {
    preview_type: Option<Code>,
    type_code: Option<Code>,
    #[serde(rename = "type")]
    kind: Option<Code>,
    preview_status: Option<Code>,
    status_code: Option<Code>,
    status: Option<Code>,
    reason: Option<String>,
    status_msg: Option<String>,
    message: Option<String>,
    msg: Option<String>,
    detail: Option<String>,
}

impl From<CandidateFields> for PreviewCandidate {
    fn from(fields: CandidateFields) -> Self {
        Self {
            preview_type: first_code([fields.preview_type, fields.type_code, fields.kind]),
            preview_status: first_code([fields.preview_status, fields.status_code, fields.status]),
            reason: [
                fields.reason,
                fields.status_msg,
                fields.message,
                fields.msg,
                fields.detail,
            ]
            .into_iter()
            .flatten()
            .find(|s| !s.trim().is_empty()),
        }
    }
}

/// The file version and its available preview candidates.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct PreviewResultRespData {
    /// Resolved version. Pass it to the download when no version was requested.
    #[serde(default, deserialize_with = "decimal_string")]
    pub version: Option<String>,
    /// Artifacts in server order. An omitted list remains absent.
    pub preview_results: Option<Vec<PreviewCandidate>>,
}

impl_resp!(PreviewResultResp, PreviewResultRespData);

#[derive(Serialize)]
struct PreviewRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<&'a str>,
}

impl MediaResource<'_> {
    /// Discover previews for an uploaded file with a user or tenant token and
    /// `drive:file:download`. Pass `None` to let Drive resolve the version.
    ///
    /// This read uses the configured retry policy. It never polls or downloads.
    /// To fetch a ready artifact, pass its type and the requested or resolved
    /// version to [Self::preview_download].
    pub async fn preview_result(
        &self,
        file_token: &str,
        version: Option<&str>,
        option: &RequestOption,
    ) -> Result<PreviewResultResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("file_token", file_token)?;
        let version = version.map(str::trim);
        if version == Some("") {
            return Err(LarkError::IllegalParam("version cannot be blank".into()));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/drive/v1/medias/:file_token/preview_result",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("file_token", file_token)
        .json_body(&PreviewRequest { version })?
        .send_response::<PreviewResultRespData, PreviewResultResp>()
        .await
    }
}
