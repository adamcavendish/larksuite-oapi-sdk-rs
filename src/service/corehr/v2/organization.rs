use super::{
    Address, CompanyV2Resource, CostCenterV2Resource, Currency, CustomFieldData, Enum,
    FieldVariableValueI18n, FieldVariableValueToObject, FieldVariableValueToRecord, I18n, I18nV2,
    LocationV2Resource, PhoneNumberAndAreaCode, ProbationV2Resource, V2,
};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_tenant_json, validate_user_or_tenant_json};

/// Company timeline.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CompanyTimeline {
    /// Company version data.
    #[serde(default)]
    pub company_version_data: Option<Vec<CompanyVersionData>>,
    /// Type.
    #[serde(default, rename = "type")]
    pub type_: Option<Enum>,
    /// Industry list.
    #[serde(default)]
    pub industry_list: Option<Vec<Enum>>,
    /// Legal representative.
    #[serde(default)]
    pub legal_representative: Option<Vec<I18n>>,
    /// Post code.
    #[serde(default)]
    pub post_code: Option<String>,
    /// Tax payer ID.
    #[serde(default)]
    pub tax_payer_id: Option<String>,
    /// Confidential.
    #[serde(default)]
    pub confidential: Option<bool>,
    /// Sub type list.
    #[serde(default)]
    pub sub_type_list: Option<Vec<Enum>>,
    /// Branch company.
    #[serde(default)]
    pub branch_company: Option<bool>,
    /// Primary manager.
    #[serde(default)]
    pub primary_manager: Option<Vec<I18n>>,
    /// Currency.
    #[serde(default)]
    pub currency: Option<Currency>,
    /// Phone.
    #[serde(default)]
    pub phone: Option<PhoneNumberAndAreaCode>,
    /// Fax.
    #[serde(default)]
    pub fax: Option<PhoneNumberAndAreaCode>,
    /// Registered office address.
    #[serde(default)]
    pub registered_office_address: Option<Vec<I18n>>,
    /// Office address.
    #[serde(default)]
    pub office_address: Option<Vec<I18n>>,
    /// Registered office address info.
    #[serde(default)]
    pub registered_office_address_info: Option<Address>,
    /// Office address info.
    #[serde(default)]
    pub office_address_info: Option<Address>,
}
redacted_debug!(CompanyTimeline);

/// Company version data.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CompanyVersionData {
    /// Company ID.
    #[serde(default)]
    pub company_id: Option<String>,
    /// Company version ID.
    #[serde(default)]
    pub company_version_id: Option<String>,
    /// Company names.
    #[serde(default)]
    pub company_names: Option<Vec<I18n>>,
    /// Parent company ID.
    #[serde(default)]
    pub parent_company_id: Option<String>,
    /// Effective date.
    #[serde(default)]
    pub effective_date: Option<String>,
    /// Expiration date.
    #[serde(default)]
    pub expiration_date: Option<String>,
    /// Active.
    #[serde(default)]
    pub active: Option<bool>,
    /// Descriptions.
    #[serde(default)]
    pub descriptions: Option<Vec<I18n>>,
    /// Code.
    #[serde(default)]
    pub code: Option<String>,
}
redacted_debug!(CompanyVersionData);

/// Cost center timeline.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CostCenterTimeline {
    /// Cost center ID.
    #[serde(default)]
    pub cost_center_id: Option<String>,
    /// Version ID.
    #[serde(default)]
    pub version_id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<Vec<I18n>>,
    /// Code.
    #[serde(default)]
    pub code: Option<String>,
    /// Parent cost center ID.
    #[serde(default)]
    pub parent_cost_center_id: Option<String>,
    /// Managers.
    #[serde(default)]
    pub managers: Option<Vec<String>>,
    /// Description.
    #[serde(default)]
    pub description: Option<Vec<I18n>>,
    /// Effective date.
    #[serde(default)]
    pub effective_date: Option<String>,
    /// Expiration date.
    #[serde(default)]
    pub expiration_date: Option<String>,
    /// Active.
    #[serde(default)]
    pub active: Option<bool>,
}
redacted_debug!(CostCenterTimeline);

/// Cost center tree.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CostCenterTree {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Level.
    #[serde(default)]
    pub level: Option<i64>,
    /// Children.
    #[serde(default)]
    pub children: Option<Vec<String>>,
}
redacted_debug!(CostCenterTree);

/// Request body for create emp custom org employee custom org.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CreateEmpCustomOrgEmployeeCustomOrgReqBody {
    /// User ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// Object API name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_api_name: Option<String>,
    /// Custom org with rates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_org_with_rates: Option<Vec<CustomOrgWithRate>>,
    /// Start reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_reason: Option<String>,
    /// Effective time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_time: Option<String>,
}
redacted_debug!(CreateEmpCustomOrgEmployeeCustomOrgReqBody);

/// Response data for create emp custom org employee custom org.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateEmpCustomOrgEmployeeCustomOrgRespData {
    /// Job data custom org ID.
    #[serde(default)]
    pub job_data_custom_org_id: Option<String>,
    /// Version ID.
    #[serde(default)]
    pub version_id: Option<String>,
}
redacted_debug!(CreateEmpCustomOrgEmployeeCustomOrgRespData);

/// Response data for create process query flow data template.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateProcessQueryFlowDataTemplateRespData {
    /// Field values.
    #[serde(default)]
    pub field_values: Option<Vec<ProcessFormVariableV2>>,
    /// Error info.
    #[serde(default)]
    pub error_info: Option<String>,
}
redacted_debug!(CreateProcessQueryFlowDataTemplateRespData);

/// Response data for create process start.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateProcessStartRespData {
    /// Process ID.
    #[serde(default)]
    pub process_id: Option<String>,
}
redacted_debug!(CreateProcessStartRespData);

/// Custom org list.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CustomOrgList {
    /// Custom org name.
    #[serde(default)]
    pub custom_org_name: Option<I18nV2>,
    /// Custom org ID.
    #[serde(default)]
    pub custom_org_id: Option<String>,
    /// Rate.
    #[serde(default)]
    pub rate: Option<String>,
}
redacted_debug!(CustomOrgList);

/// Custom org with rate.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CustomOrgWithRate {
    /// ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Rate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rate: Option<String>,
}
redacted_debug!(CustomOrgWithRate);

/// Request body for del employee custom org.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct DelEmployeeCustomOrgReqBody {
    /// User ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// Job data custom org ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_data_custom_org_id: Option<String>,
    /// Version ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
    /// Object API name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_api_name: Option<String>,
}
redacted_debug!(DelEmployeeCustomOrgReqBody);

/// Response data for del employee custom org.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct DelEmployeeCustomOrgRespData {
    /// Data.
    #[serde(default)]
    pub data: Option<String>,
}
redacted_debug!(DelEmployeeCustomOrgRespData);

/// Request body for edit emp custom org employee custom org.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct EditEmpCustomOrgEmployeeCustomOrgReqBody {
    /// User ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// Object API name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub object_api_name: Option<String>,
    /// Job data custom org ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_data_custom_org_id: Option<String>,
    /// Version ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
    /// Custom org with rates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_org_with_rates: Option<Vec<CustomOrgWithRate>>,
    /// Effective time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_time: Option<String>,
    /// Start reason.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_reason: Option<String>,
}
redacted_debug!(EditEmpCustomOrgEmployeeCustomOrgReqBody);

/// Response data for edit emp custom org employee custom org.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct EditEmpCustomOrgEmployeeCustomOrgRespData {
    /// Data.
    #[serde(default)]
    pub data: Option<String>,
}
redacted_debug!(EditEmpCustomOrgEmployeeCustomOrgRespData);

/// Request body for edit probation.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct EditProbationReqBody {
    /// Employment ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub employment_id: Option<String>,
    /// Probation start date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probation_start_date: Option<String>,
    /// Probation expected end date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probation_expected_end_date: Option<String>,
    /// Probation outcome.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probation_outcome: Option<String>,
    /// Actual probation end date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual_probation_end_date: Option<String>,
    /// Probation extend expected end date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub probation_extend_expected_end_date: Option<String>,
    /// Extended probation period duration.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extended_probation_period_duration: Option<i64>,
    /// Extended probation period unit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extended_probation_period_unit: Option<String>,
    /// Notes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// Self review.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_review: Option<String>,
    /// Custom fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_fields: Option<Vec<CustomFieldData>>,
}
redacted_debug!(EditProbationReqBody);

/// Emp custom org list.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct EmpCustomOrgList {
    /// Custom org list.
    #[serde(default)]
    pub custom_org_list: Option<Vec<CustomOrgList>>,
    /// Effective time.
    #[serde(default)]
    pub effective_time: Option<String>,
    /// Start reason.
    #[serde(default)]
    pub start_reason: Option<String>,
    /// Job data custom org ID.
    #[serde(default)]
    pub job_data_custom_org_id: Option<String>,
    /// Version ID.
    #[serde(default)]
    pub version_id: Option<String>,
    /// Object API name.
    #[serde(default)]
    pub object_api_name: Option<String>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
}
redacted_debug!(EmpCustomOrgList);

/// Response data for employment custom org record employee custom org.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct EmploymentCustomOrgRecordEmployeeCustomOrgRespData {
    /// Custom org list.
    #[serde(default)]
    pub custom_org_list: Option<Vec<EmpCustomOrgList>>,
}
redacted_debug!(EmploymentCustomOrgRecordEmployeeCustomOrgRespData);

/// Field variable sub value for review.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct FieldVariableSubValueForReview {
    /// Key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<FieldVariableValueToForReview>,
}
redacted_debug!(FieldVariableSubValueForReview);

/// Field variable value to file for write.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct FieldVariableValueToFileForWrite {
    /// Open file ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_file_id: Option<String>,
    /// File name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    /// Length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<i64>,
}
redacted_debug!(FieldVariableValueToFileForWrite);

/// Field variable value to for review.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct FieldVariableValueToForReview {
    /// Text value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_value: Option<String>,
    /// Bool value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bool_value: Option<bool>,
    /// Number value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number_value: Option<String>,
    /// Enum value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enum_value: Option<String>,
    /// Date value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_value: Option<String>,
    /// Date time value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_time_value: Option<String>,
    /// Localized value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub i18n_value: Option<FieldVariableValueI18n>,
    /// Object value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_value: Option<FieldVariableValueToObject>,
    /// Department value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_value: Option<String>,
    /// Employment value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub employment_value: Option<String>,
    /// List values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_values: Option<Vec<String>>,
    /// File value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_value: Option<FieldVariableValueToFileForWrite>,
    /// Record values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_values: Option<Vec<FieldVariableValueToRecord>>,
}
redacted_debug!(FieldVariableValueToForReview);

/// Location timeline.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct LocationTimeline {
    /// Location version data.
    #[serde(default)]
    pub location_version_data: Option<Vec<LocationVersionData>>,
    /// Address.
    #[serde(default)]
    pub address: Option<Vec<Address>>,
}
redacted_debug!(LocationTimeline);

/// Location version data.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct LocationVersionData {
    /// Location ID.
    #[serde(default)]
    pub location_id: Option<String>,
    /// Location version ID.
    #[serde(default)]
    pub location_version_id: Option<String>,
    /// Location names.
    #[serde(default)]
    pub location_names: Option<Vec<I18n>>,
    /// Parent location ID.
    #[serde(default)]
    pub parent_location_id: Option<String>,
    /// Effective date.
    #[serde(default)]
    pub effective_date: Option<String>,
    /// Expiration date.
    #[serde(default)]
    pub expiration_date: Option<String>,
    /// Active.
    #[serde(default)]
    pub active: Option<bool>,
    /// Descriptions.
    #[serde(default)]
    pub descriptions: Option<Vec<I18n>>,
    /// Code.
    #[serde(default)]
    pub code: Option<String>,
    /// Location usages.
    #[serde(default)]
    pub location_usages: Option<Vec<Enum>>,
    /// Locale.
    #[serde(default)]
    pub locale: Option<Enum>,
    /// Time zone ID.
    #[serde(default)]
    pub time_zone_id: Option<String>,
    /// Display language ID.
    #[serde(default)]
    pub display_language_id: Option<String>,
    /// Working hours type ID.
    #[serde(default)]
    pub working_hours_type_id: Option<String>,
}
redacted_debug!(LocationVersionData);

/// Process form variable v2.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct ProcessFormVariableV2 {
    /// Variable API name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable_api_name: Option<String>,
    /// Variable value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable_value: Option<FieldVariableValueToForReview>,
    /// Sub values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_values: Option<Vec<FieldVariableSubValueForReview>>,
}
redacted_debug!(ProcessFormVariableV2);

/// Request body for query multi timeline company.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct QueryMultiTimelineCompanyReqBody {
    /// Company IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub company_ids: Option<Vec<String>>,
    /// Start date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    /// End date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_date: Option<String>,
    /// Fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<String>>,
}
redacted_debug!(QueryMultiTimelineCompanyReqBody);

/// Response data for query multi timeline company.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct QueryMultiTimelineCompanyRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<CompanyTimeline>>,
}
redacted_debug!(QueryMultiTimelineCompanyRespData);

/// Request body for query multi timeline cost center.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct QueryMultiTimelineCostCenterReqBody {
    /// Cost center IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_center_ids: Option<Vec<String>>,
    /// Effective date start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_date_start: Option<String>,
    /// Effective date end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_date_end: Option<String>,
    /// Fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<String>>,
}
redacted_debug!(QueryMultiTimelineCostCenterReqBody);

/// Response data for query multi timeline cost center.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct QueryMultiTimelineCostCenterRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<CostCenterTimeline>>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
}
redacted_debug!(QueryMultiTimelineCostCenterRespData);

/// Request body for query multi timeline location.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct QueryMultiTimelineLocationReqBody {
    /// Location IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location_ids: Option<Vec<String>>,
    /// Start date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
    /// End date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_date: Option<String>,
    /// Fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<Vec<String>>,
}
redacted_debug!(QueryMultiTimelineLocationReqBody);

/// Response data for query multi timeline location.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct QueryMultiTimelineLocationRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<LocationTimeline>>,
}
redacted_debug!(QueryMultiTimelineLocationRespData);

/// Query process flow data template req.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct QueryProcessFlowDataTemplateReq {
    /// Flow definition ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow_definition_id: Option<String>,
    /// Variable API names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variable_api_names: Option<Vec<String>>,
}
redacted_debug!(QueryProcessFlowDataTemplateReq);

/// Response data for querybyid employee custom org.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct QuerybyidEmployeeCustomOrgRespData {
    /// Custom org.
    #[serde(default)]
    pub custom_org: Option<Vec<EmpCustomOrgList>>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
}
redacted_debug!(QuerybyidEmployeeCustomOrgRespData);

/// Signature file using field info.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct SignatureFileUsingFieldInfo {
    /// Source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Enum>,
    /// Apiname.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apiname: Option<String>,
    /// Formula.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
}
redacted_debug!(SignatureFileUsingFieldInfo);

/// Start process param.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct StartProcessParam {
    /// Flow definition ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow_definition_id: Option<String>,
    /// Initiator ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initiator_id: Option<String>,
    /// System initiator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_initiator: Option<bool>,
    /// Flow data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow_data: Option<Vec<ProcessFormVariableV2>>,
}
redacted_debug!(StartProcessParam);

/// Request body for tree cost center.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct TreeCostCenterReqBody {
    /// Cost center ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_center_id: Option<String>,
    /// Need inactive.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need_inactive: Option<bool>,
    /// Effective date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_date: Option<String>,
}
redacted_debug!(TreeCostCenterReqBody);

/// Response data for tree cost center.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct TreeCostCenterRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<CostCenterTree>>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Reject export.
    #[serde(default)]
    pub reject_export: Option<bool>,
}
redacted_debug!(TreeCostCenterRespData);
impl_resp_v2!(
    QueryMultiTimelineCompanyResp,
    QueryMultiTimelineCompanyRespData,
    redacted
);

/// Query parameters for `cost_center.query_multi_timeline`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct QueryMultiTimelineCostCenterQuery {
    /// Maximum 100 results per page.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
    /// User ID type.
    pub user_id_type: Option<String>,
}
redacted_debug!(QueryMultiTimelineCostCenterQuery);
impl_resp_v2!(
    QueryMultiTimelineCostCenterResp,
    QueryMultiTimelineCostCenterRespData,
    redacted
);

/// Query parameters for `cost_center.tree`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct TreeCostCenterQuery {
    /// Maximum 100 results per page.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
    /// User ID type.
    pub user_id_type: Option<String>,
}
redacted_debug!(TreeCostCenterQuery);
impl_resp_v2!(TreeCostCenterResp, TreeCostCenterRespData, redacted);
impl_resp_v2!(
    CreateEmpCustomOrgEmployeeCustomOrgResp,
    CreateEmpCustomOrgEmployeeCustomOrgRespData,
    redacted
);
impl_resp_v2!(
    DelEmployeeCustomOrgResp,
    DelEmployeeCustomOrgRespData,
    redacted
);
impl_resp_v2!(
    EditEmpCustomOrgEmployeeCustomOrgResp,
    EditEmpCustomOrgEmployeeCustomOrgRespData,
    redacted
);

/// Query parameters for `employee_custom_org.list_records`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct EmploymentCustomOrgRecordEmployeeCustomOrgQuery {
    /// User IDs.
    pub user_ids: Option<Vec<String>>,
    /// User ID type.
    pub user_id_type: Option<String>,
    /// Object API names.
    pub object_api_names: Option<Vec<String>>,
}
redacted_debug!(EmploymentCustomOrgRecordEmployeeCustomOrgQuery);
impl_resp_v2!(
    EmploymentCustomOrgRecordEmployeeCustomOrgResp,
    EmploymentCustomOrgRecordEmployeeCustomOrgRespData,
    redacted
);

/// Query parameters for `employee_custom_org.get`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct QuerybyidEmployeeCustomOrgQuery {
    /// Job data custom org ID.
    pub job_data_custom_org_id: Option<String>,
    /// Version ID.
    pub version_id: Option<Vec<String>>,
    /// Object API name.
    pub object_api_name: Option<String>,
    /// User ID type.
    pub user_id_type: Option<String>,
}
redacted_debug!(QuerybyidEmployeeCustomOrgQuery);
impl_resp_v2!(
    QuerybyidEmployeeCustomOrgResp,
    QuerybyidEmployeeCustomOrgRespData,
    redacted
);
impl_resp_v2!(
    QueryMultiTimelineLocationResp,
    QueryMultiTimelineLocationRespData,
    redacted
);
impl_resp_v2!(
    CreateProcessQueryFlowDataTemplateResp,
    CreateProcessQueryFlowDataTemplateRespData,
    redacted
);

/// Query parameters for `process_start.create`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct CreateProcessStartQuery {
    /// User ID type.
    pub user_id_type: Option<String>,
    /// Department ID type.
    pub department_id_type: Option<String>,
}
redacted_debug!(CreateProcessStartQuery);
impl_resp_v2!(CreateProcessStartResp, CreateProcessStartRespData, redacted);

/// Operations for employee custom org.
pub struct EmployeeCustomOrgResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for flow data template.
pub struct FlowDataTemplateResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for process start.
pub struct ProcessStartResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V2<'a> {
    /// Access employee custom org operations.
    pub fn employee_custom_org(&self) -> EmployeeCustomOrgResource<'a> {
        EmployeeCustomOrgResource {
            config: self.approval_groups.config,
        }
    }

    /// Access flow data template operations.
    pub fn flow_data_template(&self) -> FlowDataTemplateResource<'a> {
        FlowDataTemplateResource {
            config: self.approval_groups.config,
        }
    }

    /// Access process start operations.
    pub fn process_start(&self) -> ProcessStartResource<'a> {
        ProcessStartResource {
            config: self.approval_groups.config,
        }
    }
}

impl CompanyV2Resource<'_> {
    /// POST `/open-apis/corehr/v2/companies/query_multi_timeline`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn query_multi_timeline(
        &self,
        body: &QueryMultiTimelineCompanyReqBody,
        option: &RequestOption,
    ) -> Result<QueryMultiTimelineCompanyResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/companies/query_multi_timeline",
            vec![AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_v2_response::<QueryMultiTimelineCompanyRespData, QueryMultiTimelineCompanyResp>()
        .await
    }
}

impl CostCenterV2Resource<'_> {
    /// POST `/open-apis/corehr/v2/cost_centers/query_multi_timeline`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn query_multi_timeline(
        &self,
        query: &QueryMultiTimelineCostCenterQuery,
        body: &QueryMultiTimelineCostCenterReqBody,
        option: &RequestOption,
    ) -> Result<QueryMultiTimelineCostCenterResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        if query
            .page_size
            .is_some_and(|size| !(1..=100).contains(&size))
        {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 100",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/cost_centers/query_multi_timeline",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .query("user_id_type", query.user_id_type.as_deref())
        .without_replay()
        .json_body(body)?
        .send_v2_response::<QueryMultiTimelineCostCenterRespData, QueryMultiTimelineCostCenterResp>(
        )
        .await
    }

    /// POST `/open-apis/corehr/v2/cost_centers/tree`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn tree(
        &self,
        query: &TreeCostCenterQuery,
        body: &TreeCostCenterReqBody,
        option: &RequestOption,
    ) -> Result<TreeCostCenterResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        if query
            .page_size
            .is_some_and(|size| !(1..=100).contains(&size))
        {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 100",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/cost_centers/tree",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .query("user_id_type", query.user_id_type.as_deref())
        .without_replay()
        .json_body(body)?
        .send_v2_response::<TreeCostCenterRespData, TreeCostCenterResp>()
        .await
    }
}

impl EmployeeCustomOrgResource<'_> {
    /// POST `/open-apis/corehr/v2/custom_org/create_emp_custom_org`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        user_id_type: Option<&str>,
        body: &CreateEmpCustomOrgEmployeeCustomOrgReqBody,
        option: &RequestOption,
    ) -> Result<CreateEmpCustomOrgEmployeeCustomOrgResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/custom_org/create_emp_custom_org",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<CreateEmpCustomOrgEmployeeCustomOrgRespData, _>()
        .await
    }

    /// POST `/open-apis/corehr/v2/custom_org/del`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn delete(
        &self,
        user_id_type: Option<&str>,
        body: &DelEmployeeCustomOrgReqBody,
        option: &RequestOption,
    ) -> Result<DelEmployeeCustomOrgResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/custom_org/del",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<DelEmployeeCustomOrgRespData, DelEmployeeCustomOrgResp>()
        .await
    }

    /// POST `/open-apis/corehr/v2/custom_org/edit_emp_custom_org`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn edit(
        &self,
        user_id_type: Option<&str>,
        body: &EditEmpCustomOrgEmployeeCustomOrgReqBody,
        option: &RequestOption,
    ) -> Result<EditEmpCustomOrgEmployeeCustomOrgResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/custom_org/edit_emp_custom_org",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<EditEmpCustomOrgEmployeeCustomOrgRespData, _>()
        .await
    }

    /// GET `/open-apis/corehr/v2/custom_org/employment_custom_org_record`. Requires a tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn list_records(
        &self,
        query: &EmploymentCustomOrgRecordEmployeeCustomOrgQuery,
        option: &RequestOption,
    ) -> Result<EmploymentCustomOrgRecordEmployeeCustomOrgResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/corehr/v2/custom_org/employment_custom_org_record",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query_values("user_ids", query.user_ids.as_deref())
        .query("user_id_type", query.user_id_type.as_deref())
        .query_values("object_api_names", query.object_api_names.as_deref())
        .retry_same_request()
        .send_v2_response::<EmploymentCustomOrgRecordEmployeeCustomOrgRespData, _>()
        .await
    }

    /// GET `/open-apis/corehr/v2/custom_org/querybyid`. Requires a tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get(
        &self,
        query: &QuerybyidEmployeeCustomOrgQuery,
        option: &RequestOption,
    ) -> Result<QuerybyidEmployeeCustomOrgResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/corehr/v2/custom_org/querybyid",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query(
            "job_data_custom_org_id",
            query.job_data_custom_org_id.as_deref(),
        )
        .query_values("version_id", query.version_id.as_deref())
        .query("object_api_name", query.object_api_name.as_deref())
        .query("user_id_type", query.user_id_type.as_deref())
        .retry_same_request()
        .send_v2_response::<QuerybyidEmployeeCustomOrgRespData, QuerybyidEmployeeCustomOrgResp>()
        .await
    }
}

impl LocationV2Resource<'_> {
    /// POST `/open-apis/corehr/v2/locations/query_multi_timeline`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn query_multi_timeline(
        &self,
        body: &QueryMultiTimelineLocationReqBody,
        option: &RequestOption,
    ) -> Result<QueryMultiTimelineLocationResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/locations/query_multi_timeline",
            vec![AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_v2_response::<QueryMultiTimelineLocationRespData, QueryMultiTimelineLocationResp>()
        .await
    }
}

impl ProbationV2Resource<'_> {
    /// POST `/open-apis/corehr/v2/probation/edit`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn edit(
        &self,
        user_id_type: Option<&str>,
        body: &EditProbationReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/probation/edit",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }
}

impl FlowDataTemplateResource<'_> {
    /// POST `/open-apis/corehr/v2/query_flow_data_template`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        user_id_type: Option<&str>,
        body: &QueryProcessFlowDataTemplateReq,
        option: &RequestOption,
    ) -> Result<CreateProcessQueryFlowDataTemplateResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/query_flow_data_template",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<CreateProcessQueryFlowDataTemplateRespData, _>()
        .await
    }
}

impl ProcessStartResource<'_> {
    /// POST `/open-apis/corehr/v2/process_start`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        query: &CreateProcessStartQuery,
        body: &StartProcessParam,
        option: &RequestOption,
    ) -> Result<CreateProcessStartResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        if body.system_initiator == Some(false)
            && body
                .initiator_id
                .as_deref()
                .is_none_or(|id| id.trim().is_empty())
        {
            return Err(LarkError::missing(
                "initiator_id",
                "a user-initiated process requires initiator_id",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/corehr/v2/process_start",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type.as_deref())
        .query("department_id_type", query.department_id_type.as_deref())
        .without_replay()
        .json_body(body)?
        .send_v2_response::<CreateProcessStartRespData, CreateProcessStartResp>()
        .await
    }
}
