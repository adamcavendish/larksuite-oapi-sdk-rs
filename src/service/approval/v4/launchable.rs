use http::header::AUTHORIZATION;
use serde::{Deserialize, Serialize};

use super::ApprovalDefinitionResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest};

/// Filters for the approval definitions the current user can initiate.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct SearchLaunchableApprovalsQuery<'a> {
    pub keyword: Option<&'a str>,
    pub locale: Option<&'a str>,
    pub page: PageQuery<'a>,
}

impl<'a> SearchLaunchableApprovalsQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// The service decides whether a search without a keyword is allowed.
    pub fn keyword(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.keyword = value.into();
        self
    }

    pub fn locale(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.locale = value.into();
        self
    }

    /// Set a page size from 1 to 100, or omit it for the service default.
    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }
}

#[derive(Serialize)]
struct SearchBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    keyword: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    locale: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_size: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_token: Option<&'a str>,
}

/// One approval definition visible to the calling user.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct LaunchableApproval {
    pub approval_code: Option<String>,
    pub approval_name: Option<String>,
    pub description: Option<String>,
    /// External approvals use `create_link` to start the workflow.
    pub is_external: Option<bool>,
    /// The SDK returns this link without following it.
    pub create_link: Option<String>,
}

/// A single page of launchable approval definitions.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SearchLaunchableApprovalsRespData {
    pub approvals: Option<Vec<LaunchableApproval>>,
    pub has_more: Option<bool>,
    pub page_token: Option<String>,
}

impl SearchLaunchableApprovalsRespData {
    /// Return the opaque cursor only when the service reports another page.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

/// A user-visible approval definition. Keep the requested approval code for later use.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ApprovalDetail {
    pub approval_name: Option<String>,
    /// JSON text describing the form controls. Submitting an instance requires
    /// the values of those controls in a separate payload.
    pub form: Option<String>,
    pub node_list: Option<Vec<ApprovalDetailNode>>,
}

/// A workflow node and the choices available to the initiator.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ApprovalDetailNode {
    pub name: Option<String>,
    pub node_id: Option<String>,
    pub custom_node_id: Option<String>,
    /// Examples include `AND`, `OR`, `SEQUENTIAL`, and `CC_NODE`.
    pub node_type: Option<String>,
    /// Whether the initiator must choose approvers for this node.
    pub need_approver: Option<bool>,
    pub approver_chosen_multi: Option<bool>,
    pub approver_chosen_range: Option<Vec<ApprovalApproverRange>>,
    pub require_signature: Option<bool>,
}

/// A set of approvers that the initiator can choose from.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ApprovalApproverRange {
    /// 0 for the whole company, 1 for roles, 2 for users.
    pub approver_range_type: Option<i32>,
    /// Role IDs or user open IDs, depending on the range type.
    pub approver_range_ids: Option<Vec<String>>,
}

impl_resp!(
    SearchLaunchableApprovalsResp,
    SearchLaunchableApprovalsRespData
);
impl_resp!(GetApprovalDetailResp, ApprovalDetail);

impl ApprovalDefinitionResource<'_> {
    /// Search one page of approvals the current user can initiate.
    ///
    /// Requires a user access token with the `approval:approval:read` scope.
    /// Custom `Authorization` headers and file download mode are rejected.
    /// Pass the cursor back unchanged with the same filters. For external
    /// approvals, use [`LaunchableApproval::create_link`].
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::approval::SearchLaunchableApprovalsQuery;
    /// use larksuite_oapi_sdk_rs::service::common::PageQuery;
    /// # async fn example(client: &LarkClient, token: String) -> Result<(), LarkError> {
    /// let option = RequestOption {
    ///     user_access_token: Some(token),
    ///     ..Default::default()
    /// };
    /// let definitions = client.approval().approval;
    /// let query = SearchLaunchableApprovalsQuery::new()
    ///     .keyword("Leave")
    ///     .locale("en-US")
    ///     .page(PageQuery::new().page_size(20));
    /// let first = definitions.search_launchable(&query, &option).await?;
    /// if let Some(cursor) = first.data.as_ref().and_then(|page| page.next_page_token()) {
    ///     let next = query.page(query.page.page_token(cursor));
    ///     let second = definitions.search_launchable(&next, &option).await?;
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn search_launchable(
        &self,
        query: &SearchLaunchableApprovalsQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchLaunchableApprovalsResp, LarkError> {
        self.validate_user_read(option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/approval/v4/approvals/search_launchable",
            vec![AccessTokenType::User],
            option,
        )
        .json_body(&SearchBody {
            keyword: query.keyword,
            locale: query.locale,
            page_size: query.page.page_size,
            page_token: query.page.page_token,
        })?
        .send_response::<SearchLaunchableApprovalsRespData, SearchLaunchableApprovalsResp>()
        .await
    }

    /// Read a native approval's form snapshot and workflow nodes as the current user.
    ///
    /// Requires a user access token with the `approval:approval:read` scope.
    /// Custom `Authorization` headers and file download mode are rejected.
    /// Pass the raw approval code directly if you already know it. For the
    /// tenant-level definition, use [`Self::get`].
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// # async fn example(client: &LarkClient, token: String, code: &str) -> Result<(), LarkError> {
    /// let option = RequestOption {
    ///     user_access_token: Some(token),
    ///     ..Default::default()
    /// };
    /// let response = client.approval().approval
    ///     .get_detail(code, Some("en-US"), &option).await?;
    /// if let Some(detail) = response.data {
    ///     let form_snapshot = detail.form;
    ///     let nodes = detail.node_list;
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get_detail(
        &self,
        approval_code: &str,
        locale: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetApprovalDetailResp, LarkError> {
        self.validate_user_read(option)?;
        if matches!(approval_code.trim(), "" | "." | "..") {
            return Err(LarkError::IllegalParam("invalid approval_code".into()));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/approval/v4/approvals/:approval_code/detail",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("approval_code", approval_code)
        .query("locale", locale)
        .send_response::<ApprovalDetail, GetApprovalDetailResp>()
        .await
    }

    fn validate_user_read(&self, option: &RequestOption) -> Result<(), LarkError> {
        if option
            .user_access_token
            .as_deref()
            .is_none_or(|token| token.trim().is_empty())
        {
            return Err(LarkError::IllegalParam(
                "Launchable approvals require a user access token".into(),
            ));
        }
        // The transport applies custom headers after the selected bearer token.
        if self.config.default_headers().contains_key(AUTHORIZATION)
            || option
                .headers
                .as_ref()
                .is_some_and(|h| h.contains_key(AUTHORIZATION))
        {
            return Err(LarkError::IllegalParam(
                "Authorization cannot override the approval user token".into(),
            ));
        }
        // Download mode skips JSON decoding, including the platform error code.
        if option.file_download {
            return Err(LarkError::IllegalParam(
                "Approval definitions do not support file_download".into(),
            ));
        }
        Ok(())
    }
}
