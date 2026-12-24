use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::{GetTaskResp, Node, TaskData, TaskResource};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    FromRawResponse, RestRequest, validate_path_id, validate_user_or_tenant_json,
};

/// State of the work reported by Wiki, independent of the HTTP request's success.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WikiTaskState {
    /// All reported operations completed successfully.
    Succeeded,
    /// The task is still running.
    Processing,
    /// At least one operation failed.
    Failed,
    /// The results are empty or contain an unfamiliar status.
    Unknown,
}

/// One snapshot from the Wiki task endpoint.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct WikiTaskData<T> {
    /// The result for the requested task type.
    pub task: T,
}

/// State of an individual space or node deletion.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct DeleteResult {
    /// Original platform value, including unrecognized values.
    pub status: String,
    /// Optional explanation from Wiki.
    pub status_msg: Option<String>,
}
redacted_debug!(DeleteResult);

impl DeleteResult {
    /// Classify a delete status without changing the original text.
    pub fn state(&self) -> WikiTaskState {
        match self.status.trim().to_ascii_lowercase().as_str() {
            "success" => WikiTaskState::Succeeded,
            "processing" => WikiTaskState::Processing,
            "failure" | "failed" => WikiTaskState::Failed,
            _ => WikiTaskState::Unknown,
        }
    }
}

/// A node deletion uses the generic result field on the wire.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct DeleteNodeTask {
    /// Wiki may omit this ID. Retain the ID from submission.
    pub task_id: Option<String>,
    /// The node deletion result, including subtree operations.
    pub simple_task_result: DeleteResult,
}
redacted_debug!(DeleteNodeTask);
impl_resp!(
    GetDeleteNodeTaskResp,
    WikiTaskData<DeleteNodeTask>,
    redacted
);

/// A space deletion has its own result field.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct DeleteSpaceTask {
    /// Wiki may omit this ID. Retain the ID from submission.
    pub task_id: Option<String>,
    /// The space deletion result.
    pub delete_space_result: DeleteResult,
}
redacted_debug!(DeleteSpaceTask);
impl_resp!(
    GetDeleteSpaceTaskResp,
    WikiTaskData<DeleteSpaceTask>,
    redacted
);

/// One item in a Drive document migration to Wiki.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MoveDocsToWikiResult {
    /// Zero indicates completion, one indicates processing and negatives indicate failure.
    pub status: i32,
    /// Optional description of this item's state.
    pub status_msg: Option<String>,
    /// Destination node, when available.
    pub node: Option<Node>,
}
redacted_debug!(MoveDocsToWikiResult);

/// A migration can report different outcomes for individual nodes.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MoveDocsToWikiTask {
    /// Wiki may omit this ID. Retain the ID from submission.
    pub task_id: Option<String>,
    /// All results in server order.
    pub move_result: Vec<MoveDocsToWikiResult>,
}
redacted_debug!(MoveDocsToWikiTask);
impl_resp!(
    GetMoveDocsToWikiTaskResp,
    WikiTaskData<MoveDocsToWikiTask>,
    redacted
);

impl MoveDocsToWikiTask {
    /// A failure takes precedence. Only a nonempty list of zeros means success.
    pub fn state(&self) -> WikiTaskState {
        let results = &self.move_result;
        if results.iter().any(|item| item.status < 0) {
            WikiTaskState::Failed
        } else if results.is_empty() || results.iter().any(|item| item.status > 1) {
            WikiTaskState::Unknown
        } else if results.iter().any(|item| item.status == 1) {
            WikiTaskState::Processing
        } else {
            WikiTaskState::Succeeded
        }
    }
}

impl TaskResource<'_> {
    fn request<'a>(
        &'a self,
        task_id: &str,
        task_type: &str,
        option: &'a RequestOption,
    ) -> Result<RestRequest<'a>, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("task_id", task_id)?;
        if task_type.trim().is_empty() {
            return Err(LarkError::IllegalParam("missing Wiki task type".into()));
        }
        Ok(RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/wiki/v2/tasks/:task_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("task_id", task_id)
        .query("task_type", task_type))
    }

    /// Read an arbitrary Wiki task as JSON with the creator's user or tenant token.
    pub async fn get(
        &self,
        task_id: &str,
        task_type: &str,
        option: &RequestOption,
    ) -> Result<GetTaskResp, LarkError> {
        self.request(task_id, task_type, option)?
            .send_response::<TaskData, GetTaskResp>()
            .await
    }

    pub(super) async fn read_task<T, R>(
        &self,
        task_id: &str,
        task_type: &str,
        option: &RequestOption,
    ) -> Result<R, LarkError>
    where
        T: DeserializeOwned + Send,
        R: FromRawResponse<T>,
    {
        let (response, raw) = self
            .request(task_id, task_type, option)?
            .send::<T>()
            .await?;
        if raw.data.is_none() {
            return Err(response.invalid_sensitive_response("Wiki task", "missing task result"));
        }
        Ok(R::from_raw_response(response, raw))
    }

    /// Read a node deletion as the submitting user or tenant with `wiki:space:read`.
    /// Normal read retries apply. This does not poll.
    pub async fn get_delete_node(
        &self,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<GetDeleteNodeTaskResp, LarkError> {
        self.read_task(task_id, "delete_node", option).await
    }

    /// Read a space deletion as the submitting user or tenant with `wiki:space:read`.
    /// Normal read retries apply. This does not poll.
    pub async fn get_delete_space(
        &self,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<GetDeleteSpaceTaskResp, LarkError> {
        self.read_task(task_id, "delete_space", option).await
    }

    /// Read a migration as the submitting user or tenant with `wiki:space:read`.
    /// Normal read retries apply. This does not poll.
    pub async fn get_move_docs_to_wiki(
        &self,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<GetMoveDocsToWikiTaskResp, LarkError> {
        self.read_task(task_id, "move", option).await
    }
}
