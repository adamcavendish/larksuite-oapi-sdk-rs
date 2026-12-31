use super::{ApprovalInstanceResource, ApprovalTaskResource, V4};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json, validate_user_or_tenant_json};

/// Request body for add cc instance.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct AddCcInstanceReqBody {
    /// Instance code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_code: Option<String>,
    /// Cc user IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cc_user_ids: Option<Vec<String>>,
    /// Comment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}
redacted_debug!(AddCcInstanceReqBody);

/// Request body for add sign task.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct AddSignTaskReqBody {
    /// Instance code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_code: Option<String>,
    /// Task ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// Comment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// Add sign user IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add_sign_user_ids: Option<Vec<String>>,
    /// Add sign type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add_sign_type: Option<i64>,
    /// Approval method.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval_method: Option<i64>,
}
redacted_debug!(AddSignTaskReqBody);

/// Response data for detail instance.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct DetailInstanceRespData {
    /// Definition name.
    #[serde(default)]
    pub definition_name: Option<String>,
    /// Start time.
    #[serde(default)]
    pub start_time: Option<String>,
    /// End time.
    #[serde(default)]
    pub end_time: Option<String>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Serial number.
    #[serde(default)]
    pub serial_number: Option<String>,
    /// Department ID.
    #[serde(default)]
    pub department_id: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
    /// Form.
    #[serde(default)]
    pub form: Option<String>,
    /// Tasks.
    #[serde(default)]
    pub tasks: Option<Vec<UatInstanceTask>>,
    /// Comments.
    #[serde(default)]
    pub comments: Option<Vec<UatInstanceComment>>,
    /// Operation records.
    #[serde(default)]
    pub operation_records: Option<Vec<UatInstanceTimeline>>,
    /// Definition code.
    #[serde(default)]
    pub definition_code: Option<String>,
    /// Reverted.
    #[serde(default)]
    pub reverted: Option<bool>,
    /// Instance code.
    #[serde(default)]
    pub instance_code: Option<String>,
    /// Current nodes.
    #[serde(default)]
    pub current_nodes: Option<Vec<UatCurrentNode>>,
}
redacted_debug!(DetailInstanceRespData);

/// District.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct District {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Level.
    #[serde(default)]
    pub level: Option<String>,
    /// Has sub district.
    #[serde(default)]
    pub has_sub_district: Option<bool>,
    /// Parent districts.
    #[serde(default)]
    pub parent_districts: Option<Vec<DistrictBaseInfo>>,
}
redacted_debug!(District);

/// District base info.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct DistrictBaseInfo {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Level.
    #[serde(default)]
    pub level: Option<String>,
}
redacted_debug!(DistrictBaseInfo);

/// Empty assignee.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct EmptyAssignee {
    /// Type.
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "type")]
    pub type_: Option<i64>,
    /// User ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}
redacted_debug!(EmptyAssignee);

/// File.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct File {
    /// URL.
    #[serde(default)]
    pub url: Option<String>,
    /// File size.
    #[serde(default)]
    pub file_size: Option<i64>,
    /// Title.
    #[serde(default)]
    pub title: Option<String>,
    /// Type.
    #[serde(default, rename = "type")]
    pub type_: Option<String>,
}
redacted_debug!(File);

/// Request body for forward task.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct ForwardTaskReqBody {
    /// Instance code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_code: Option<String>,
    /// Task ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// Transfer user ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transfer_user_id: Option<String>,
    /// Comment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}
redacted_debug!(ForwardTaskReqBody);

/// Response data for initiated instance.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct InitiatedInstanceRespData {
    /// Instances.
    #[serde(default)]
    pub instances: Option<Vec<UatInstance>>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Count.
    #[serde(default)]
    pub count: Option<i64>,
}
redacted_debug!(InitiatedInstanceRespData);

/// Response data for list district.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ListDistrictRespData {
    /// Version.
    #[serde(default)]
    pub version: Option<String>,
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<District>>,
}
redacted_debug!(ListDistrictRespData);

/// Response data for list task.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ListTaskRespData {
    /// Tasks.
    #[serde(default)]
    pub tasks: Option<Vec<UatTask>>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Count.
    #[serde(default)]
    pub count: Option<i64>,
}
redacted_debug!(ListTaskRespData);

/// Pair.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct Pair {
    /// Key.
    #[serde(default)]
    pub key: Option<String>,
    /// Value.
    #[serde(default)]
    pub value: Option<String>,
}
redacted_debug!(Pair);

/// Request body for pass task.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct PassTaskReqBody {
    /// Instance code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_code: Option<String>,
    /// Task ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// Form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    /// Comment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}
redacted_debug!(PassTaskReqBody);

/// Request body for recall instance.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct RecallInstanceReqBody {
    /// Instance code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_code: Option<String>,
}
redacted_debug!(RecallInstanceReqBody);

/// Request body for refuse task.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct RefuseTaskReqBody {
    /// Instance code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_code: Option<String>,
    /// Task ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// Comment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}
redacted_debug!(RefuseTaskReqBody);

/// Request body for remind instance.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct RemindInstanceReqBody {
    /// Instance code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_code: Option<String>,
    /// Task IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_ids: Option<Vec<String>>,
    /// Comment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
}
redacted_debug!(RemindInstanceReqBody);

/// Request body for rollback task.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct RollbackTaskReqBody {
    /// Instance code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_code: Option<String>,
    /// Task ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// Comment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// Node IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_ids: Option<Vec<String>>,
}
redacted_debug!(RollbackTaskReqBody);

/// Request body for search district.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct SearchDistrictReqBody {
    /// District IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub district_ids: Option<Vec<String>>,
    /// Keyword.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
}
redacted_debug!(SearchDistrictReqBody);

/// Response data for search district.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct SearchDistrictRespData {
    /// Version.
    #[serde(default)]
    pub version: Option<String>,
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<District>>,
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
}
redacted_debug!(SearchDistrictRespData);

/// Request body for subscription instance.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct SubscriptionInstanceReqBody {
    /// Subscription type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription_type: Option<String>,
}
redacted_debug!(SubscriptionInstanceReqBody);

/// Request body for subscription task.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct SubscriptionTaskReqBody {
    /// Subscription type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription_type: Option<String>,
}
redacted_debug!(SubscriptionTaskReqBody);

/// Uat current node.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UatCurrentNode {
    /// Node ID.
    #[serde(default)]
    pub node_id: Option<String>,
    /// Node name.
    #[serde(default)]
    pub node_name: Option<String>,
    /// Type.
    #[serde(default, rename = "type")]
    pub type_: Option<String>,
    /// Approvers.
    #[serde(default)]
    pub approvers: Option<Vec<UatTaskUser>>,
}
redacted_debug!(UatCurrentNode);

/// Uat instance.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UatInstance {
    /// Instance status.
    #[serde(default)]
    pub instance_status: Option<String>,
    /// Definition code.
    #[serde(default)]
    pub definition_code: Option<String>,
    /// Initiator.
    #[serde(default)]
    pub initiator: Option<String>,
    /// Initiator name.
    #[serde(default)]
    pub initiator_name: Option<String>,
    /// Instance code.
    #[serde(default)]
    pub instance_code: Option<String>,
    /// Definition group ID.
    #[serde(default)]
    pub definition_group_id: Option<String>,
    /// Definition group name.
    #[serde(default)]
    pub definition_group_name: Option<String>,
    /// Definition name.
    #[serde(default)]
    pub definition_name: Option<String>,
    /// Summaries.
    #[serde(default)]
    pub summaries: Option<Vec<Pair>>,
    /// Instance external ID.
    #[serde(default)]
    pub instance_external_id: Option<String>,
    /// Link.
    #[serde(default)]
    pub link: Option<String>,
}
redacted_debug!(UatInstance);

/// Uat instance comment.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UatInstanceComment {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Comment.
    #[serde(default)]
    pub comment: Option<String>,
    /// Create time.
    #[serde(default)]
    pub create_time: Option<String>,
    /// Files.
    #[serde(default)]
    pub files: Option<Vec<File>>,
}
redacted_debug!(UatInstanceComment);

/// Uat instance task.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UatInstanceTask {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
    /// Node ID.
    #[serde(default)]
    pub node_id: Option<String>,
    /// Node name.
    #[serde(default)]
    pub node_name: Option<String>,
    /// Type.
    #[serde(default, rename = "type")]
    pub type_: Option<String>,
    /// Start time.
    #[serde(default)]
    pub start_time: Option<String>,
    /// End time.
    #[serde(default)]
    pub end_time: Option<String>,
}
redacted_debug!(UatInstanceTask);

/// Uat instance timeline.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UatInstanceTimeline {
    /// Type.
    #[serde(default, rename = "type")]
    pub type_: Option<String>,
    /// Create time.
    #[serde(default)]
    pub create_time: Option<String>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Cc user IDs.
    #[serde(default)]
    pub cc_user_ids: Option<Vec<String>>,
    /// Task ID.
    #[serde(default)]
    pub task_id: Option<String>,
    /// Comment.
    #[serde(default)]
    pub comment: Option<String>,
    /// Node ID.
    #[serde(default)]
    pub node_id: Option<String>,
    /// Files.
    #[serde(default)]
    pub files: Option<Vec<File>>,
}
redacted_debug!(UatInstanceTimeline);

/// Uat task.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UatTask {
    /// Topic.
    #[serde(default)]
    pub topic: Option<String>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Title.
    #[serde(default)]
    pub title: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
    /// Instance status.
    #[serde(default)]
    pub instance_status: Option<String>,
    /// Definition code.
    #[serde(default)]
    pub definition_code: Option<String>,
    /// Initiator.
    #[serde(default)]
    pub initiator: Option<String>,
    /// Initiator name.
    #[serde(default)]
    pub initiator_name: Option<String>,
    /// Task ID.
    #[serde(default)]
    pub task_id: Option<String>,
    /// Instance code.
    #[serde(default)]
    pub instance_code: Option<String>,
    /// Definition group ID.
    #[serde(default)]
    pub definition_group_id: Option<String>,
    /// Definition group name.
    #[serde(default)]
    pub definition_group_name: Option<String>,
    /// Definition name.
    #[serde(default)]
    pub definition_name: Option<String>,
    /// Summaries.
    #[serde(default)]
    pub summaries: Option<Vec<Pair>>,
    /// Instance external ID.
    #[serde(default)]
    pub instance_external_id: Option<String>,
    /// Task external ID.
    #[serde(default)]
    pub task_external_id: Option<String>,
    /// Support API operate.
    #[serde(default)]
    pub support_api_operate: Option<bool>,
    /// Link.
    #[serde(default)]
    pub link: Option<String>,
}
redacted_debug!(UatTask);

/// Uat task user.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UatTaskUser {
    /// Task ID.
    #[serde(default)]
    pub task_id: Option<String>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
}
redacted_debug!(UatTaskUser);

/// Query parameters for `district.list`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct ListDistrictQuery {
    /// Maximum 100 results per page. Defaults to 20.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
    /// Root district ID.
    pub root_district_id: Option<String>,
    /// List type.
    pub list_type: Option<String>,
    /// Locale.
    pub locale: Option<String>,
}
redacted_debug!(ListDistrictQuery);
impl_resp_v2!(ListDistrictResp, ListDistrictRespData, redacted);

/// Query parameters for `district.search`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct SearchDistrictQuery {
    /// Locale.
    pub locale: Option<String>,
    /// Page size.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
}
redacted_debug!(SearchDistrictQuery);
impl_resp_v2!(SearchDistrictResp, SearchDistrictRespData, redacted);

/// Query parameters for `instance.detail`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct DetailInstanceQuery {
    /// Instance code.
    pub instance_code: Option<String>,
    /// Locale.
    pub locale: Option<String>,
    /// User ID type.
    pub user_id_type: Option<String>,
}
redacted_debug!(DetailInstanceQuery);
impl_resp_v2!(DetailInstanceResp, DetailInstanceRespData, redacted);

/// Query parameters for `instance.initiated`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct InitiatedInstanceQuery {
    /// Maximum 100 results per page. Defaults to 100.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
    /// Locale.
    pub locale: Option<String>,
    /// Definition code.
    pub definition_code: Option<String>,
    /// Start of the search interval in Unix seconds.
    pub start_timestamp: Option<String>,
    /// End of the search interval in Unix seconds.
    pub end_timestamp: Option<String>,
    /// Keyword.
    pub keyword: Option<String>,
    /// User ID type.
    pub user_id_type: Option<String>,
}
redacted_debug!(InitiatedInstanceQuery);
impl_resp_v2!(InitiatedInstanceResp, InitiatedInstanceRespData, redacted);

/// Query parameters for `task.list`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct ListTaskQuery {
    /// Maximum 100 results per page. Defaults to 100.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
    /// Topic.
    pub topic: Option<String>,
    /// Locale.
    pub locale: Option<String>,
    /// Definition code.
    pub definition_code: Option<String>,
    /// Start of the search interval in Unix seconds.
    pub start_timestamp: Option<String>,
    /// End of the search interval in Unix seconds.
    pub end_timestamp: Option<String>,
    /// Keyword.
    pub keyword: Option<String>,
    /// User ID type.
    pub user_id_type: Option<String>,
}
redacted_debug!(ListTaskQuery);
impl_resp_v2!(ListTaskResp, ListTaskRespData, redacted);

/// Operations for district.
pub struct DistrictResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V4<'a> {
    /// Access district operations.
    pub fn district(&self) -> DistrictResource<'a> {
        DistrictResource {
            config: self.approval.config,
        }
    }
}

fn validate_page_size(page_size: Option<i64>) -> Result<(), LarkError> {
    if page_size.is_some_and(|size| !(1..=100).contains(&size)) {
        return Err(LarkError::IllegalParam(
            "page_size must be between 1 and 100".into(),
        ));
    }
    Ok(())
}

impl DistrictResource<'_> {
    /// GET `/open-apis/approval/v4/districts`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn list(
        &self,
        query: &ListDistrictQuery,
        option: &RequestOption,
    ) -> Result<ListDistrictResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_page_size(query.page_size)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/approval/v4/districts",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .query("root_district_id", query.root_district_id.as_deref())
        .query("list_type", query.list_type.as_deref())
        .query("locale", query.locale.as_deref())
        .retry_same_request()
        .send_v2_response::<ListDistrictRespData, ListDistrictResp>()
        .await
    }

    /// POST `/open-apis/approval/v4/districts/search`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn search(
        &self,
        query: &SearchDistrictQuery,
        body: &SearchDistrictReqBody,
        option: &RequestOption,
    ) -> Result<SearchDistrictResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/districts/search",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("locale", query.locale.as_deref())
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .without_replay()
        .json_body(body)?
        .send_v2_response::<SearchDistrictRespData, SearchDistrictResp>()
        .await
    }
}

fn validate_instance(code: Option<&str>) -> Result<(), LarkError> {
    if code.is_none_or(|value| value.trim().is_empty()) {
        return Err(LarkError::IllegalParam("instance_code is required".into()));
    }
    Ok(())
}

fn validate_task(instance: Option<&str>, task: Option<&str>) -> Result<(), LarkError> {
    validate_instance(instance)?;
    if task.is_none_or(|id| id.trim().is_empty()) {
        return Err(LarkError::IllegalParam("task_id is required".into()));
    }
    Ok(())
}

fn validate_comment(comment: Option<&str>) -> Result<(), LarkError> {
    if comment.is_some_and(|text| text.chars().count() > 500) {
        return Err(LarkError::IllegalParam(
            "approval comment exceeds 500 characters".into(),
        ));
    }
    Ok(())
}

impl ApprovalInstanceResource<'_> {
    /// POST `/open-apis/approval/v4/instances/add_cc`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn add_cc(
        &self,
        user_id_type: Option<&str>,
        body: &AddCcInstanceReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_instance(body.instance_code.as_deref())?;
        validate_comment(body.comment.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/instances/add_cc",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// GET `/open-apis/approval/v4/instances/detail`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn detail(
        &self,
        query: &DetailInstanceQuery,
        option: &RequestOption,
    ) -> Result<DetailInstanceResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_instance(query.instance_code.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/approval/v4/instances/detail",
            vec![AccessTokenType::User],
            option,
        )
        .query("instance_code", query.instance_code.as_deref())
        .query("locale", query.locale.as_deref())
        .query("user_id_type", query.user_id_type.as_deref())
        .retry_same_request()
        .send_v2_response::<DetailInstanceRespData, DetailInstanceResp>()
        .await
    }

    /// GET `/open-apis/approval/v4/instances/initiated`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn initiated(
        &self,
        query: &InitiatedInstanceQuery,
        option: &RequestOption,
    ) -> Result<InitiatedInstanceResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_page_size(query.page_size)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/approval/v4/instances/initiated",
            vec![AccessTokenType::User],
            option,
        )
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .query("locale", query.locale.as_deref())
        .query("definition_code", query.definition_code.as_deref())
        .query("start_timestamp", query.start_timestamp.as_deref())
        .query("end_timestamp", query.end_timestamp.as_deref())
        .query("keyword", query.keyword.as_deref())
        .query("user_id_type", query.user_id_type.as_deref())
        .retry_same_request()
        .send_v2_response::<InitiatedInstanceRespData, InitiatedInstanceResp>()
        .await
    }

    /// POST `/open-apis/approval/v4/instances/recall`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn recall(
        &self,
        body: &RecallInstanceReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_instance(body.instance_code.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/instances/recall",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// POST `/open-apis/approval/v4/instances/remind`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn remind(
        &self,
        body: &RemindInstanceReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_instance(body.instance_code.as_deref())?;
        validate_comment(body.comment.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/instances/remind",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// POST `/open-apis/approval/v4/instances/subscription`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn subscribe(
        &self,
        body: &SubscriptionInstanceReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/instances/subscription",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// DELETE `/open-apis/approval/v4/instances/subscription`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn unsubscribe(
        &self,
        subscription_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/approval/v4/instances/subscription",
            vec![AccessTokenType::User],
            option,
        )
        .query("subscription_type", subscription_type)
        .without_replay()
        .send_empty()
        .await
    }
}

impl ApprovalTaskResource<'_> {
    /// POST `/open-apis/approval/v4/tasks/add_sign`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn add_sign(
        &self,
        user_id_type: Option<&str>,
        body: &AddSignTaskReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_task(body.instance_code.as_deref(), body.task_id.as_deref())?;
        validate_comment(body.comment.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/tasks/add_sign",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// POST `/open-apis/approval/v4/tasks/forward`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn forward(
        &self,
        user_id_type: Option<&str>,
        body: &ForwardTaskReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_task(body.instance_code.as_deref(), body.task_id.as_deref())?;
        validate_comment(body.comment.as_deref())?;
        if body
            .transfer_user_id
            .as_deref()
            .is_none_or(|id| id.trim().is_empty())
        {
            return Err(LarkError::IllegalParam(
                "transfer_user_id is required".into(),
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/tasks/forward",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// GET `/open-apis/approval/v4/tasks`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn list(
        &self,
        query: &ListTaskQuery,
        option: &RequestOption,
    ) -> Result<ListTaskResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_page_size(query.page_size)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/approval/v4/tasks",
            vec![AccessTokenType::User],
            option,
        )
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .query("topic", query.topic.as_deref())
        .query("locale", query.locale.as_deref())
        .query("definition_code", query.definition_code.as_deref())
        .query("start_timestamp", query.start_timestamp.as_deref())
        .query("end_timestamp", query.end_timestamp.as_deref())
        .query("keyword", query.keyword.as_deref())
        .query("user_id_type", query.user_id_type.as_deref())
        .retry_same_request()
        .send_v2_response::<ListTaskRespData, ListTaskResp>()
        .await
    }

    /// POST `/open-apis/approval/v4/tasks/pass`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn pass(
        &self,
        body: &PassTaskReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_task(body.instance_code.as_deref(), body.task_id.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/tasks/pass",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// POST `/open-apis/approval/v4/tasks/refuse`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn refuse(
        &self,
        body: &RefuseTaskReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_task(body.instance_code.as_deref(), body.task_id.as_deref())?;
        validate_comment(body.comment.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/tasks/refuse",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// POST `/open-apis/approval/v4/tasks/rollback`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn rollback(
        &self,
        body: &RollbackTaskReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_task(body.instance_code.as_deref(), body.task_id.as_deref())?;
        validate_comment(body.comment.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/tasks/rollback",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// POST `/open-apis/approval/v4/tasks/subscription`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn subscribe(
        &self,
        body: &SubscriptionTaskReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/tasks/subscription",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// DELETE `/open-apis/approval/v4/tasks/subscription`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn unsubscribe(
        &self,
        subscription_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/approval/v4/tasks/subscription",
            vec![AccessTokenType::User],
            option,
        )
        .query("subscription_type", subscription_type)
        .without_replay()
        .send_empty()
        .await
    }
}
