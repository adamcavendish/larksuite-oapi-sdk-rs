use serde::{Deserialize, Serialize};

use super::ApprovalInstanceResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};

/// Approvers or CC recipients chosen for a single workflow node.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct ApprovalNodeUsers<'a> {
    /// Prefer the node's `custom_node_id`, falling back to `node_id`.
    pub key: &'a str,
    /// User open IDs, including when the node accepts just one user.
    pub value: &'a [&'a str],
}

impl<'a> ApprovalNodeUsers<'a> {
    pub fn new(node_id: &'a str, open_ids: &'a [&'a str]) -> Self {
        Self {
            key: node_id,
            value: open_ids,
        }
    }
}

/// Values submitted by the user initiating a native approval.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct InitiateInstanceReqBody<'a> {
    pub approval_code: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    form: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_approver_list: Option<&'a [ApprovalNodeUsers<'a>]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node_cc_list: Option<&'a [ApprovalNodeUsers<'a>]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uuid: Option<&'a str>,
}

impl<'a> InitiateInstanceReqBody<'a> {
    pub fn new(approval_code: &'a str) -> Self {
        Self {
            approval_code,
            form: None,
            node_approver_list: None,
            node_cc_list: None,
            uuid: None,
        }
    }

    /// Encode a slice of filled controls as the API's JSON array string.
    /// Each control supplies its ID, type, value and any type-specific fields.
    /// Use the definition snapshot to identify controls and fill in their values.
    pub fn form<T: Serialize>(mut self, controls: &[T]) -> Result<Self, LarkError> {
        self.form = Some(serde_json::to_string(controls).map_err(LarkError::json_encode)?);
        Ok(self)
    }

    pub fn node_approver_list(mut self, nodes: &'a [ApprovalNodeUsers<'a>]) -> Self {
        self.node_approver_list = Some(nodes);
        self
    }

    pub fn node_cc_list(mut self, nodes: &'a [ApprovalNodeUsers<'a>]) -> Self {
        self.node_cc_list = Some(nodes);
        self
    }

    /// A caller-supplied, case-insensitive key unique within the tenant.
    pub fn uuid(mut self, uuid: &'a str) -> Self {
        self.uuid = Some(uuid);
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct InitiateInstanceRespData {
    pub instance_code: Option<String>,
    pub instance_link: Option<String>,
}

impl_resp!(InitiateInstanceResp, InitiateInstanceRespData);

impl ApprovalInstanceResource<'_> {
    /// Initiate a native approval as the current user with `approval:instance:write`.
    /// For tenant submissions use [`Self::create`]. External approvals have their
    /// own [creation link](super::LaunchableApproval::create_link).
    ///
    /// The SDK sends the request once even with a UUID. A duplicate UUID returns
    /// API error 60012. Check the original outcome before resubmitting after a timeout.
    /// HTTP debug logs omit both bodies. API errors retain the platform code
    /// and available diagnostic ID while omitting server-supplied messages.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::approval::{ApprovalNodeUsers, InitiateInstanceReqBody};
    /// # async fn example(client: &LarkClient, token: String, code: &str, uuid: &str) -> Result<(), LarkError> {
    /// let option = RequestOption { user_access_token: Some(token), ..Default::default() };
    /// let approvers = [ApprovalNodeUsers::new("manager", &["ou_manager"])];
    /// let request = InitiateInstanceReqBody::new(code)
    ///     .form(&[serde_json::json!({"id":"reason","type":"input","value":"Travel"})])?
    ///     .node_approver_list(&approvers)
    ///     .uuid(uuid);
    /// let response = client.approval().instance.initiate(&request, &option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn initiate(
        &self,
        body: &InitiateInstanceReqBody<'_>,
        option: &RequestOption,
    ) -> Result<InitiateInstanceResp, LarkError> {
        validate_user_json(self.config, option)?;
        if body.approval_code.trim().is_empty() {
            return Err(LarkError::missing_parameter("approval_code"));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/instances/initiate",
            vec![AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .without_replay()
        .send_response::<InitiateInstanceRespData, InitiateInstanceResp>()
        .await
    }
}
