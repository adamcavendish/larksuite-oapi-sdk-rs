use super::TaskV2Resource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};

/// Request body for set ancestor task task.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct SetAncestorTaskTaskReqBody {
    /// Ancestor guid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ancestor_guid: Option<String>,
    /// User ID type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id_type: Option<String>,
    /// Target user ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_user_id: Option<String>,
}
redacted_debug!(SetAncestorTaskTaskReqBody);

/// Response data for task subscription task v2.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct TaskSubscriptionTaskV2RespData {
    /// Code.
    #[serde(default)]
    pub code: Option<i64>,
    /// Msg.
    #[serde(default)]
    pub msg: Option<String>,
}
redacted_debug!(TaskSubscriptionTaskV2RespData);
impl_resp_v2!(
    TaskSubscriptionTaskV2Resp,
    TaskSubscriptionTaskV2RespData,
    redacted
);

impl TaskV2Resource<'_> {
    /// POST `/open-apis/task/v2/tasks/:task_guid/set_ancestor_task`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn set_ancestor_task(
        &self,
        task_guid: &str,
        body: &SetAncestorTaskTaskReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_path_id("task_guid", task_guid)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/task/v2/tasks/:task_guid/set_ancestor_task",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("task_guid", task_guid)
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// POST `/open-apis/task/v2/task_v2/task_subscription`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn subscribe(
        &self,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<TaskSubscriptionTaskV2Resp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/task/v2/task_v2/task_subscription",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .send_v2_response::<TaskSubscriptionTaskV2RespData, TaskSubscriptionTaskV2Resp>()
        .await
    }
}
