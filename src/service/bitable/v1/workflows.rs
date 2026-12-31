use super::{AppTableFormResource, V1};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};

/// Block workflow.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct BlockWorkflow {
    /// Workflow ID.
    #[serde(default)]
    pub workflow_id: Option<String>,
    /// Title.
    #[serde(default)]
    pub title: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
}
redacted_debug!(BlockWorkflow);

/// Request body for create app table field group.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CreateAppTableFieldGroupReqBody {
    /// Field groups.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field_groups: Option<Vec<FieldGroup>>,
}
redacted_debug!(CreateAppTableFieldGroupReqBody);

/// Response data for create app table field group.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateAppTableFieldGroupRespData {
    /// Field groups.
    #[serde(default)]
    pub field_groups: Option<String>,
}
redacted_debug!(CreateAppTableFieldGroupRespData);

/// Field group.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct FieldGroup {
    /// ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Children.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<FieldGroupChild>>,
    /// Description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}
redacted_debug!(FieldGroup);

/// Field group child.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct FieldGroupChild {
    /// Type.
    #[serde(skip_serializing_if = "Option::is_none", rename = "type")]
    pub type_: Option<String>,
    /// ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}
redacted_debug!(FieldGroupChild);

/// Response data for list app block workflow.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ListAppBlockWorkflowRespData {
    /// Workflows.
    #[serde(default)]
    pub workflows: Option<Vec<BlockWorkflow>>,
}
redacted_debug!(ListAppBlockWorkflowRespData);

/// Request body for upgrade app table form.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct UpgradeAppTableFormReqBody {
    /// Form name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form_name: Option<String>,
    /// Display mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_mode: Option<String>,
}
redacted_debug!(UpgradeAppTableFormReqBody);

/// Response data for upgrade app table form.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UpgradeAppTableFormRespData {
    /// Form.
    #[serde(default)]
    pub form: Option<UpgradedForm>,
}
redacted_debug!(UpgradeAppTableFormRespData);

/// Upgraded form.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UpgradedForm {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
}
redacted_debug!(UpgradedForm);
impl_resp_v2!(
    ListAppBlockWorkflowResp,
    ListAppBlockWorkflowRespData,
    redacted
);
impl_resp_v2!(
    CreateAppTableFieldGroupResp,
    CreateAppTableFieldGroupRespData,
    redacted
);
impl_resp_v2!(
    UpgradeAppTableFormResp,
    UpgradeAppTableFormRespData,
    redacted
);

/// Operations for block workflow.
pub struct BlockWorkflowResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for field group.
pub struct FieldGroupResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V1<'a> {
    /// Access block workflow operations.
    pub fn block_workflow(&self) -> BlockWorkflowResource<'a> {
        BlockWorkflowResource {
            config: self.app.config,
        }
    }

    /// Access field group operations.
    pub fn field_group(&self) -> FieldGroupResource<'a> {
        FieldGroupResource {
            config: self.app.config,
        }
    }
}

impl BlockWorkflowResource<'_> {
    /// GET `/open-apis/bitable/v1/apps/:app_token/block_workflows`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn list(
        &self,
        app_token: &str,
        option: &RequestOption,
    ) -> Result<ListAppBlockWorkflowResp, LarkError> {
        validate_path_id("app_token", app_token)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/bitable/v1/apps/:app_token/block_workflows",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("app_token", app_token)
        .retry_same_request()
        .send_v2_response::<ListAppBlockWorkflowRespData, ListAppBlockWorkflowResp>()
        .await
    }
}

impl FieldGroupResource<'_> {
    /// POST `/open-apis/bitable/v1/apps/:app_token/tables/:table_id/field_groups`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        app_token: &str,
        table_id: &str,
        body: &CreateAppTableFieldGroupReqBody,
        option: &RequestOption,
    ) -> Result<CreateAppTableFieldGroupResp, LarkError> {
        validate_path_id("app_token", app_token)?;
        validate_path_id("table_id", table_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/bitable/v1/apps/:app_token/tables/:table_id/field_groups",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("app_token", app_token)
        .path_param("table_id", table_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<CreateAppTableFieldGroupRespData, CreateAppTableFieldGroupResp>()
        .await
    }
}

impl AppTableFormResource<'_> {
    /// POST `/open-apis/bitable/v1/apps/:app_token/tables/:table_id/forms/:form_id/upgrade`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn upgrade(
        &self,
        app_token: &str,
        table_id: &str,
        form_id: &str,
        body: &UpgradeAppTableFormReqBody,
        option: &RequestOption,
    ) -> Result<UpgradeAppTableFormResp, LarkError> {
        validate_path_id("app_token", app_token)?;
        validate_path_id("table_id", table_id)?;
        validate_path_id("form_id", form_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/bitable/v1/apps/:app_token/tables/:table_id/forms/:form_id/upgrade",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("app_token", app_token)
        .path_param("table_id", table_id)
        .path_param("form_id", form_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<UpgradeAppTableFormRespData, UpgradeAppTableFormResp>()
        .await
    }
}
