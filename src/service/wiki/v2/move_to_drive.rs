use serde::{Deserialize, Serialize};

use super::{NodeResource, TaskResource};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    RestRequest, is_unsafe_token_char, validate_path_id, validate_user_or_tenant_json,
};

/// Where a document goes when it leaves its Wiki space.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum DriveDestination<'a> {
    /// The personal Drive root of the calling user or app.
    Root,
    /// A specific Drive folder identified by its bare token.
    Folder(&'a str),
}

/// Acknowledgement of an asynchronous move.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MoveToDriveData {
    /// Keep this opaque ID for [TaskResource::get_move_to_drive].
    pub task_id: String,
}

impl_resp!(MoveToDriveResp, MoveToDriveData);

/// A snapshot of the move returned by the Wiki task endpoint.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MoveToDriveTaskData {
    /// Task details for this read.
    pub task: MoveToDriveTask,
}

/// Task metadata and the result specific to moving a Wiki node into Drive.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MoveToDriveTask {
    /// The platform may omit this field. Keep the ID from submission.
    pub task_id: Option<String>,
    /// Check the status here even when the HTTP request succeeded.
    pub move_wiki_to_docs_result: MoveToDriveResult,
}

/// The document is in Drive only when [Self::status] is zero.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MoveToDriveResult {
    /// Zero means success, 1 means processing and -1 means failure.
    /// Other values are preserved for callers to handle as unknown.
    pub status: i32,
    /// Platform description of the current state.
    pub status_msg: Option<String>,
    /// Destination document token when available.
    pub obj_token: Option<String>,
    /// Destination document type, such as `docx`.
    pub obj_type: Option<String>,
    /// Destination document URL when available.
    pub url: Option<String>,
}

impl_resp!(GetMoveToDriveTaskResp, MoveToDriveTaskData);

fn validate_token(name: &str, token: &str) -> Result<(), LarkError> {
    validate_path_id(name, token)?;
    if token.chars().any(is_unsafe_token_char) {
        return Err(LarkError::IllegalParam(format!("expected a bare {name}")));
    }
    Ok(())
}

impl NodeResource<'_> {
    /// Submit a move out of Wiki with a user or tenant token and `space:document:move`.
    ///
    /// Use the Wiki node token. On completion the node leaves the Wiki tree
    /// and inherits the destination's permissions. The SDK sends one request
    /// without retries, redirects, root lookup or polling.
    pub async fn move_to_drive(
        &self,
        node_token: &str,
        destination: DriveDestination<'_>,
        option: &RequestOption,
    ) -> Result<MoveToDriveResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_token("node_token", node_token)?;
        let folder_token = match destination {
            DriveDestination::Root => None,
            DriveDestination::Folder(token) => {
                validate_token("folder_token", token)?;
                Some(token)
            }
        };

        #[derive(Serialize)]
        struct MoveToDrive<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            folder_token: Option<&'a str>,
        }

        let response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/wiki/v2/nodes/:node_token/move_wiki_to_docs",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("node_token", node_token)
        .json_body(&MoveToDrive { folder_token })?
        .without_replay()
        .send_response::<MoveToDriveData, MoveToDriveResp>()
        .await?;
        if response
            .data
            .as_ref()
            .is_none_or(|data| validate_path_id("task_id", &data.task_id).is_err())
        {
            return Err(response
                .api_resp
                .invalid_sensitive_response("Wiki move to Drive", "missing or invalid task ID"));
        }
        Ok(response)
    }
}

impl TaskResource<'_> {
    /// Read one move result with the same user or tenant identity that
    /// submitted it and `wiki:space:read`. Normal read retries apply.
    /// A processing result requires a later explicit read.
    pub async fn get_move_to_drive(
        &self,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<GetMoveToDriveTaskResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("task_id", task_id)?;
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/wiki/v2/tasks/:task_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("task_id", task_id)
        .query("task_type", "move_wiki_to_docs")
        .send_response::<MoveToDriveTaskData, GetMoveToDriveTaskResp>()
        .await?;
        if response.data.is_none() {
            return Err(response
                .api_resp
                .invalid_sensitive_response("Wiki task", "missing move result"));
        }
        Ok(response)
    }
}
