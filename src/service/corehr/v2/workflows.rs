//! CoreHR onboarding, search and severance workflows.

use serde::{Deserialize, Serialize};

use super::{
    CustomFieldData, DepartmentV2Resource, Enum, I18nV2, ListData, ObjectFieldData,
    PreHireV2Resource, ProbationV2Resource, SearchDepartmentV2Resp, SearchProbationV2Resp,
};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    PageIteratorState, PageQuery, RestRequest, impl_page_iterator_controls, page_iterator_next,
    validate_path_id, validate_tenant_json, validate_user_or_tenant_json,
};

/// Onboarding flows configured for the tenant.
pub struct OnboardingFlowV2Resource<'a> {
    pub(super) config: &'a Config,
}

/// Severance application reads and writes.
pub struct SeverancePayV2Resource<'a> {
    pub(super) config: &'a Config,
}

/// Flow identifier and localized name.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct OnboardingFlow {
    /// Onboarding flow identifier.
    pub id: Option<String>,
    /// Localized flow name.
    pub name: Option<I18nV2>,
}
redacted_debug!(OnboardingFlow);

/// The service returns `flow_list` without a continuation cursor.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ListOnboardingFlowV2RespData {
    /// Configured onboarding flows.
    #[serde(default)]
    pub flow_list: Vec<OnboardingFlow>,
}
redacted_debug!(ListOnboardingFlowV2RespData);

impl_resp_v2!(
    ListOnboardingFlowV2Resp,
    ListOnboardingFlowV2RespData,
    redacted
);

/// Add or remove approvers for a single onboarding task.
#[derive(Clone, Default, Serialize)]
#[non_exhaustive]
pub struct AddOrRemoveApproverPreHireV2ReqBody {
    /// Either `add_approver` or `remove_approver`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approve_type: Option<String>,
    /// Identifier of the onboarding task.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// Reasons configured in the onboarding flow. Required for additions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_approver_reasons: Vec<String>,
    /// Employment IDs to add or remove.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approver_employment_ids: Vec<String>,
    /// Optional note, up to 500 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}
redacted_debug!(AddOrRemoveApproverPreHireV2ReqBody);

/// Whether the approver change succeeded.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct AddOrRemoveApproverPreHireV2RespData {
    /// Whether the service applied the requested change.
    pub success: Option<bool>,
}
redacted_debug!(AddOrRemoveApproverPreHireV2RespData);

impl_resp_v2!(
    AddOrRemoveApproverPreHireV2Resp,
    AddOrRemoveApproverPreHireV2RespData,
    redacted
);

/// Compensation components. Preserve amounts and coefficients as decimal strings.
#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SeverancePayInfo {
    /// Compensation category.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severance_pay_type: Option<Enum>,
    /// Standard severance amount.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_severance_pay_amount: Option<String>,
    /// Additional compensation above the standard amount.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exceeding_severance_pay_amount: Option<String>,
    /// Currency code for the amounts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    /// Explanation supplied for the reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_explanation: Option<String>,
    /// First month of the standard compensation base period (YYYY-MM).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_compensation_start_month: Option<String>,
    /// Last month of the standard compensation base period (YYYY-MM).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_compensation_end_month: Option<String>,
    /// Base used to compute standard compensation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_compensation_base: Option<String>,
    /// Multiplier used to compute standard compensation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_compensation_coefficient: Option<String>,
    /// Actual standard compensation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_standard_amount: Option<String>,
    /// First month of the notice pay base period (YYYY-MM).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_compensation_start_month: Option<String>,
    /// Last month of the notice pay base period (YYYY-MM).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_compensation_end_month: Option<String>,
    /// Base used to compute notice pay.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_compensation_base: Option<String>,
    /// Multiplier used to compute notice pay.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_compensation_coefficient: Option<String>,
    /// Calculated payment in lieu of notice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_compensation_amount: Option<String>,
    /// Actual payment in lieu of notice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_notice_payment_amount: Option<String>,
    /// First month of the excess compensation base period (YYYY-MM).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exceeding_base_start_month: Option<String>,
    /// Last month of the excess compensation base period (YYYY-MM).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exceeding_base_end_month: Option<String>,
    /// Base used to compute excess compensation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exceeding_compensation_base: Option<String>,
    /// Multiplier used to compute excess compensation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exceeding_compensation_coefficient: Option<String>,
    /// Actual payment above the standard amount.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_excess_amount: Option<String>,
    /// First month of the variable pay base period (YYYY-MM).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_floating_base_start_month: Option<String>,
    /// Last month of the variable pay base period (YYYY-MM).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_floating_base_end_month: Option<String>,
    /// Base used to compute variable pay.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_floating_base: Option<String>,
    /// Multiplier used to compute variable pay.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_floating_coefficient: Option<String>,
    /// Calculated variable payment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_floating_amount: Option<String>,
    /// Actual variable payment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_other_floating_amount: Option<String>,
    /// Calculated total payment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expect_severance_pay_amount: Option<String>,
    /// Actual total payment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severance_pay_amount: Option<String>,
    /// Maximum payment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severance_pay_upper_limit: Option<String>,
    /// Explanation of the calculation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severance_pay_calculate_explanation: Option<String>,
    /// Unit of the standard compensation multiplier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standard_compensation_unit: Option<Enum>,
    /// Unit of the notice pay multiplier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_compensation_unit: Option<Enum>,
    /// Unit of the excess compensation multiplier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exceeding_compensation_unit: Option<Enum>,
    /// Unit of the variable pay multiplier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_floating_unit: Option<Enum>,
}
redacted_debug!(SeverancePayInfo);

/// A severance application with the requested fields.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct SeverancePay {
    /// Severance application identifier.
    pub severance_pay_id: Option<String>,
    /// Linked offboarding record identifier.
    pub offboarding_id: Option<String>,
    /// Employment ID of the affected employee.
    pub employment_id: Option<String>,
    /// Application approval status.
    pub status: Option<Enum>,
    /// Calculation status.
    pub calculate_status: Option<Enum>,
    /// Last day of employment in YYYY-MM-DD format.
    pub offboarding_date: Option<String>,
    /// Compensation amounts and calculation parameters.
    pub severance_pay_info: Option<SeverancePayInfo>,
    /// Application start time in Unix seconds.
    pub apply_initiating_time: Option<String>,
    /// Approval process identifier.
    pub process_id: Option<String>,
    /// Offboarding reason.
    pub reason: Option<Enum>,
    /// Explanation supplied for the reason.
    pub reason_explanation: Option<String>,
    /// Employment ID of the person initiating the application.
    pub initiator_id: Option<String>,
    /// Application completion time in Unix seconds.
    pub apply_finish_time: Option<String>,
    /// Signing method.
    pub sign_type: Option<Enum>,
    /// Last month of social insurance contributions.
    pub social_insurance_end_date: Option<String>,
    /// Last month of provident fund contributions.
    pub provident_fund_end_date: Option<String>,
    /// Evaluation outcome.
    pub evaluation_result: Option<Enum>,
    /// Withdrawal reason. An empty string preserves the existing reason.
    pub withdrawn_reason: Option<String>,
    /// Employment IDs of people following the application.
    #[serde(default)]
    pub followers: Vec<String>,
    /// Creation time in Unix seconds.
    pub created_time: Option<String>,
    /// Last modification time in Unix seconds.
    pub updated_time: Option<String>,
    /// Custom fields defined by the tenant.
    #[serde(default)]
    pub custom_fields: Vec<CustomFieldData>,
    /// Signed document identifiers, including any re-signings.
    #[serde(default)]
    pub signature_file_ids: Vec<String>,
    /// Reason API names ordered from the root to the selected reason.
    #[serde(default)]
    pub reason_chain: Vec<String>,
}
redacted_debug!(SeverancePay);

/// Filter applications and select the fields to return.
#[derive(Clone, Default, Serialize)]
#[non_exhaustive]
pub struct QuerySeverancePayV2ReqBody {
    /// Filter by employee identifiers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub employment_ids: Vec<String>,
    /// Filter by application identifiers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub severance_pay_ids: Vec<String>,
    /// Filter by application statuses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub statuses: Vec<String>,
    /// Filter by calculation statuses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calculate_statuses: Vec<String>,
    /// Earliest application start time in Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apply_initiating_time_start: Option<String>,
    /// Latest application start time in Unix seconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apply_initiating_time_end: Option<String>,
    /// Start of the offboarding date range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offboarding_date_start: Option<String>,
    /// End of the offboarding date range.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offboarding_date_end: Option<String>,
    /// Field names to include in each result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub select_fields: Vec<String>,
}
redacted_debug!(QuerySeverancePayV2ReqBody);

/// One page of applications. The service encodes the total as a string.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct QuerySeverancePayV2RespData {
    /// Applications in this page.
    #[serde(default)]
    pub items: Vec<SeverancePay>,
    /// Opaque continuation cursor.
    pub page_token: Option<String>,
    /// Whether another page is available.
    pub has_more: Option<bool>,
    /// Count of matching applications, encoded as text.
    pub total: Option<String>,
}
redacted_debug!(QuerySeverancePayV2RespData);

impl_resp_v2!(
    QuerySeverancePayV2Resp,
    QuerySeverancePayV2RespData,
    redacted
);

/// Start a severance application for an employee.
#[derive(Clone, Default, Serialize)]
#[non_exhaustive]
pub struct SubmitSeverancePayV2ReqBody {
    /// Employment ID of the affected employee.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub employment_id: Option<String>,
    /// Last day of employment in YYYY-MM-DD format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offboarding_date: Option<String>,
    /// Identifier of the involuntary offboarding reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offboarding_reason_unique_identifier: Option<String>,
    /// Employment ID of the person initiating the application.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initiator_id: Option<String>,
    /// Compensation amounts and calculation parameters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severance_pay_info: Option<SeverancePayInfo>,
    /// Custom fields defined by the tenant.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_fields: Vec<ObjectFieldData>,
}
redacted_debug!(SubmitSeverancePayV2ReqBody);

/// Identifiers and initial status of the submitted application.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct SubmitSeverancePayV2RespData {
    /// Severance application identifier.
    pub severance_pay_id: Option<String>,
    /// Employment ID of the affected employee.
    pub employment_id: Option<String>,
    /// Application approval status.
    pub status: Option<Enum>,
    /// Approval process identifier.
    pub process_id: Option<String>,
    /// Creation time in Unix seconds.
    pub created_time: Option<String>,
}
redacted_debug!(SubmitSeverancePayV2RespData);

impl_resp_v2!(
    SubmitSeverancePayV2Resp,
    SubmitSeverancePayV2RespData,
    redacted
);

/// Update named fields of an application.
#[derive(Clone, Default, Serialize)]
#[non_exhaustive]
pub struct EditSeverancePayV2ReqBody {
    /// Severance application identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severance_pay_id: Option<String>,
    /// Operator ID. Omit to let the system act.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator_id: Option<String>,
    /// Fields to edit and their encoded values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub update_data: Vec<ObjectFieldData>,
}
redacted_debug!(EditSeverancePayV2ReqBody);

/// Updated fields returned by CoreHR.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct EditSeverancePayV2RespData {
    /// Fields returned after the edit.
    #[serde(default)]
    pub data: Vec<ObjectFieldData>,
}
redacted_debug!(EditSeverancePayV2RespData);

impl_resp_v2!(EditSeverancePayV2Resp, EditSeverancePayV2RespData, redacted);

/// Revoke an application, optionally recording a reason.
#[derive(Clone, Default, Serialize)]
#[non_exhaustive]
pub struct RevokeSeverancePayV2ReqBody {
    /// Severance application identifier.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severance_pay_id: Option<String>,
    /// Operator ID. Omit to let the system act.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub operator_id: Option<String>,
    /// Withdrawal reason. An empty string preserves the existing reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub withdrawn_reason: Option<String>,
}
redacted_debug!(RevokeSeverancePayV2ReqBody);

impl_resp_v2!(RevokeSeverancePayV2Resp, (), redacted);

/// Optional identifier formats for CoreHR requests.
#[derive(Clone, Copy, Debug, Default)]
#[non_exhaustive]
pub struct CorehrIdTypes<'a> {
    /// User identifier format, such as `open_id`.
    pub user_id_type: Option<&'a str>,
    /// Department identifier format, such as `department_id`.
    pub department_id_type: Option<&'a str>,
}

impl OnboardingFlowV2Resource<'_> {
    /// List configured flows with a tenant token.
    pub async fn list(
        &self,
        page: PageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListOnboardingFlowV2Resp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/corehr/v2/onboarding_flows",
            vec![AccessTokenType::Tenant],
            option,
        )
        .page_query(page)
        .send_v2_response::<ListOnboardingFlowV2RespData, ListOnboardingFlowV2Resp>()
        .await
    }
}

impl PreHireV2Resource<'_> {
    /// Change approvers once with a tenant token. Adding approvers requires configured reasons.
    pub async fn add_or_remove_approver(
        &self,
        pre_hire_id: &str,
        body: &AddOrRemoveApproverPreHireV2ReqBody,
        option: &RequestOption,
    ) -> Result<AddOrRemoveApproverPreHireV2Resp, LarkError> {
        validate_tenant_json(self.config, option)?;
        validate_path_id("pre_hire_id", pre_hire_id)?;
        let valid_action = match body.approve_type.as_deref() {
            Some("add_approver") => {
                !body.add_approver_reasons.is_empty()
                    && body
                        .add_approver_reasons
                        .iter()
                        .all(|v| !v.trim().is_empty())
            }
            Some("remove_approver") => true,
            _ => false,
        };
        if !valid_action
            || body
                .task_id
                .as_deref()
                .is_none_or(|id| id.trim().is_empty())
            || body.approver_employment_ids.is_empty()
            || body
                .approver_employment_ids
                .iter()
                .any(|id| id.trim().is_empty())
            || body
                .note
                .as_deref()
                .is_some_and(|note| note.chars().count() > 500)
        {
            return Err(LarkError::invalid(
                "approver",
                "invalid onboarding approver change",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/pre_hires/:pre_hire_id/add_or_remove_approver",
            vec![AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .path_param("pre_hire_id", pre_hire_id)
        .json_body(body)?
        .send_v2_response::<AddOrRemoveApproverPreHireV2RespData, AddOrRemoveApproverPreHireV2Resp>(
        )
        .await
    }
}

fn validate_limited_page(page: PageQuery<'_>) -> Result<(), LarkError> {
    if page.page_size.is_some_and(|n| !(1..=100).contains(&n)) {
        return Err(LarkError::out_of_range(
            "page_size",
            "page_size must be in 1..=100",
        ));
    }
    Ok(())
}

impl<'a> SeverancePayV2Resource<'a> {
    /// Read up to 100 applications per page with a tenant token. Filters belong to the JSON body.
    pub async fn query(
        &self,
        body: &QuerySeverancePayV2ReqBody,
        page: PageQuery<'_>,
        ids: CorehrIdTypes<'_>,
        option: &RequestOption,
    ) -> Result<QuerySeverancePayV2Resp, LarkError> {
        validate_tenant_json(self.config, option)?;
        validate_limited_page(page)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/severance_pays/query",
            vec![AccessTokenType::Tenant],
            option,
        )
        .page_query(page)
        .query("user_id_type", ids.user_id_type)
        .query("department_id_type", ids.department_id_type)
        .json_body(body)?
        .send_v2_response::<QuerySeverancePayV2RespData, QuerySeverancePayV2Resp>()
        .await
    }

    /// Traverse applications lazily with the same filters and ID formats.
    pub fn query_by_iterator<'b>(
        &self,
        body: &'b QuerySeverancePayV2ReqBody,
        page: PageQuery<'b>,
        ids: CorehrIdTypes<'b>,
        option: &'b RequestOption,
    ) -> QuerySeverancePayV2Iterator<'b>
    where
        'a: 'b,
    {
        QuerySeverancePayV2Iterator {
            resource: SeverancePayV2Resource {
                config: self.config,
            },
            body,
            page,
            ids,
            option,
            state: PageIteratorState::default().with_page_token(page.page_token.map(str::to_owned)),
        }
    }

    /// Submit once with a tenant token. Check the result before any manual retry.
    pub async fn submit(
        &self,
        body: &SubmitSeverancePayV2ReqBody,
        ids: CorehrIdTypes<'_>,
        option: &RequestOption,
    ) -> Result<SubmitSeverancePayV2Resp, LarkError> {
        validate_tenant_json(self.config, option)?;
        if body
            .employment_id
            .as_deref()
            .is_none_or(|id| id.trim().is_empty())
            || body.custom_fields.len() > 1000
        {
            return Err(LarkError::invalid(
                "employment_id",
                "expected an employment ID and at most 1000 custom fields",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/severance_pays/submit",
            vec![AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .query("user_id_type", ids.user_id_type)
        .query("department_id_type", ids.department_id_type)
        .json_body(body)?
        .send_v2_response::<SubmitSeverancePayV2RespData, SubmitSeverancePayV2Resp>()
        .await
    }

    /// Edit named fields once using a tenant token, without following redirects.
    pub async fn edit(
        &self,
        body: &EditSeverancePayV2ReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<EditSeverancePayV2Resp, LarkError> {
        validate_tenant_json(self.config, option)?;
        if body
            .severance_pay_id
            .as_deref()
            .is_none_or(|id| id.trim().is_empty())
            || body.update_data.is_empty()
        {
            return Err(LarkError::invalid(
                "severance_pay_id",
                "expected a severance pay ID and update data",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/severance_pays/edit",
            vec![AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .query("user_id_type", user_id_type)
        .json_body(body)?
        .send_v2_response::<EditSeverancePayV2RespData, EditSeverancePayV2Resp>()
        .await
    }

    /// Revoke once with a tenant token. Omit the operator ID for a system action.
    pub async fn revoke(
        &self,
        body: &RevokeSeverancePayV2ReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<RevokeSeverancePayV2Resp, LarkError> {
        validate_tenant_json(self.config, option)?;
        let invalid_id = |id: &str| id.trim().is_empty() || id.chars().count() > 64;
        if body.severance_pay_id.as_deref().is_none_or(invalid_id)
            || body.operator_id.as_deref().is_some_and(invalid_id)
            || body
                .withdrawn_reason
                .as_deref()
                .is_some_and(|reason| reason.chars().count() > 255)
        {
            return Err(LarkError::invalid(
                "severance_pay_id",
                "invalid severance pay ID, operator ID or withdrawal reason",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/severance_pays/revoke",
            vec![AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .query("user_id_type", user_id_type)
        .json_body(body)?
        .send_v2_response::<(), RevokeSeverancePayV2Resp>()
        .await
    }
}

/// Lazy traversal of severance applications. Limits count items across pages.
#[must_use]
pub struct QuerySeverancePayV2Iterator<'a> {
    resource: SeverancePayV2Resource<'a>,
    body: &'a QuerySeverancePayV2ReqBody,
    page: PageQuery<'a>,
    ids: CorehrIdTypes<'a>,
    option: &'a RequestOption,
    state: PageIteratorState<SeverancePay>,
}
impl_page_iterator_controls!(QuerySeverancePayV2Iterator);

impl QuerySeverancePayV2Iterator<'_> {
    /// Fetch a page only when the buffered items run out.
    pub async fn next(&mut self) -> Result<Option<SeverancePay>, LarkError> {
        page_iterator_next!(self.state, token, {
            let page = PageQuery::from_parts(self.page.page_size, token);
            let data = self
                .resource
                .query(self.body, page, self.ids, self.option)
                .await?
                .data
                .unwrap_or_default();
            Ok((Some(data.items), data.page_token, data.has_more))
        })
    }
}

impl DepartmentV2Resource<'_> {
    /// Search using a tenant or user token with the default page and ID formats.
    pub async fn search(
        &self,
        body: impl Serialize,
        option: &RequestOption,
    ) -> Result<SearchDepartmentV2Resp, LarkError> {
        self.search_by_query(body, PageQuery::new(), CorehrIdTypes::default(), option)
            .await
    }

    /// Search with pagination and identifier formats in the query string.
    pub async fn search_by_query(
        &self,
        body: impl Serialize,
        page: PageQuery<'_>,
        ids: CorehrIdTypes<'_>,
        option: &RequestOption,
    ) -> Result<SearchDepartmentV2Resp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/departments/search",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(page)
        .query("user_id_type", ids.user_id_type)
        .query("department_id_type", ids.department_id_type)
        .json_body(&body)?
        .send_v2_response::<ListData, SearchDepartmentV2Resp>()
        .await
    }
}

impl ProbationV2Resource<'_> {
    /// Search using a tenant or user token with the default page and ID formats.
    pub async fn search(
        &self,
        body: impl Serialize,
        option: &RequestOption,
    ) -> Result<SearchProbationV2Resp, LarkError> {
        self.search_by_query(body, PageQuery::new(), CorehrIdTypes::default(), option)
            .await
    }

    /// Search with pagination and identifier formats in the query string.
    pub async fn search_by_query(
        &self,
        body: impl Serialize,
        page: PageQuery<'_>,
        ids: CorehrIdTypes<'_>,
        option: &RequestOption,
    ) -> Result<SearchProbationV2Resp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_limited_page(page)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/probation/search",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(page)
        .query("user_id_type", ids.user_id_type)
        .query("department_id_type", ids.department_id_type)
        .json_body(&body)?
        .send_v2_response::<ListData, SearchProbationV2Resp>()
        .await
    }
}
