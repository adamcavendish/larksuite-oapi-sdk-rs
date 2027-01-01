use serde::{Deserialize, Serialize};

use super::PermissionMemberResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};
use crate::service::drive::validate_bare_token;

/// Access the current user wants to request from the resource owner.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum RequestedPermission {
    /// Request read access.
    View,
    /// Request editing access.
    Edit,
}

/// Permission and optional note for [PermissionMemberResource::apply].
#[derive(Clone, Copy, Serialize)]
#[must_use]
pub struct ApplyPermissionMemberReqBody<'a> {
    perm: RequestedPermission,
    #[serde(skip_serializing_if = "Option::is_none")]
    remark: Option<&'a str>,
}

impl<'a> ApplyPermissionMemberReqBody<'a> {
    /// Request the specified access without a note.
    pub fn new(perm: RequestedPermission) -> Self {
        Self { perm, remark: None }
    }

    /// Set the note shown to the owner. An empty string removes the note.
    pub fn remark(mut self, remark: &'a str) -> Self {
        self.remark = (!remark.is_empty()).then_some(remark);
        self
    }
}

/// The platform's acknowledgement of an access request.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ApplyPermissionMemberRespData {
    /// Whether the request was submitted, when reported. Approval is separate.
    pub applied: Option<bool>,
}

impl_resp!(ApplyPermissionMemberResp, ApplyPermissionMemberRespData);

impl PermissionMemberResource<'_> {
    /// Ask the owner for access using a user token with `docs:permission.member:apply`.
    /// Pass a bare token and its type (`doc`, `docx`, `sheet`, `file`, `wiki`,
    /// `bitable`, `mindnote`, `slides` or `apps`).
    ///
    /// This operation can notify the owner. It sends one request without retries
    /// or redirects. A successful submission leaves approval to the owner.
    pub async fn apply(
        &self,
        token: &str,
        token_type: &str,
        body: &ApplyPermissionMemberReqBody<'_>,
        option: &RequestOption,
    ) -> Result<ApplyPermissionMemberResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_bare_token(token)?;
        if !matches!(
            token_type,
            "doc" | "docx" | "sheet" | "file" | "wiki" | "bitable" | "mindnote" | "slides" | "apps"
        ) {
            return Err(LarkError::unsupported(
                "target_type",
                "unsupported permission request target type",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/drive/v1/permissions/:token/members/apply",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("token", token)
        .query("type", token_type)
        .json_body(body)?
        .without_replay()
        .send_response::<ApplyPermissionMemberRespData, ApplyPermissionMemberResp>()
        .await
    }
}
