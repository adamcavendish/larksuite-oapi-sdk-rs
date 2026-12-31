use super::V1;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_tenant_json, validate_user_or_tenant_json};

/// Activity.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct Activity {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<I18n>,
    /// Semester ID.
    #[serde(default)]
    pub semester_id: Option<String>,
}
redacted_debug!(Activity);

/// Field.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct Field {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<I18n>,
    /// Indicator ID.
    #[serde(default)]
    pub indicator_id: Option<String>,
    /// Parent field ID.
    #[serde(default)]
    pub parent_field_id: Option<String>,
}
redacted_debug!(Field);

/// Request body for find by page stage task.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct FindByPageStageTaskReqBody {
    /// Semester ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semester_id: Option<String>,
    /// Task option lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_option_lists: Option<Vec<i64>>,
    /// After time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_time: Option<String>,
    /// Before time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_time: Option<String>,
    /// Opaque cursor from the preceding page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    /// Page size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_size: Option<i64>,
}
redacted_debug!(FindByPageStageTaskReqBody);

/// Response data for find by page stage task.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct FindByPageStageTaskRespData {
    /// Base.
    #[serde(default)]
    pub base: Option<SemesterBaseInfo>,
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<StageTask>>,
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
}
redacted_debug!(FindByPageStageTaskRespData);

/// Request body for find by user list stage task.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct FindByUserListStageTaskReqBody {
    /// Semester ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semester_id: Option<String>,
    /// User ID lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id_lists: Option<Vec<String>>,
    /// Task option lists.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_option_lists: Option<Vec<i64>>,
    /// After time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_time: Option<String>,
    /// Before time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_time: Option<String>,
}
redacted_debug!(FindByUserListStageTaskReqBody);

/// Response data for find by user list stage task.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct FindByUserListStageTaskRespData {
    /// Base.
    #[serde(default)]
    pub base: Option<SemesterBaseInfo>,
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<StageTask>>,
}
redacted_debug!(FindByUserListStageTaskRespData);

/// Localized.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct I18n {
    /// Zh-cn.
    #[serde(default, rename = "zh-CN")]
    pub zh_cn: Option<String>,
    /// En-us.
    #[serde(default, rename = "en-US")]
    pub en_us: Option<String>,
}
redacted_debug!(I18n);

/// Indicator.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct Indicator {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<I18n>,
    /// Options.
    #[serde(default)]
    pub options: Option<Vec<IndicatorOption>>,
}
redacted_debug!(Indicator);

/// Indicator option.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct IndicatorOption {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<I18n>,
    /// Label.
    #[serde(default)]
    pub label: Option<String>,
}
redacted_debug!(IndicatorOption);

/// Response data for list semester.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ListSemesterRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<Semester>>,
}
redacted_debug!(ListSemesterRespData);

/// Request body for query review data.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct QueryReviewDataReqBody {
    /// Start time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    /// End time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    /// Stage types.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage_types: Option<Vec<String>>,
    /// Stage progress.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage_progress: Option<Vec<i64>>,
    /// Semester ID list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub semester_id_list: Option<Vec<String>>,
    /// Reviewee user ID list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewee_user_id_list: Option<Vec<String>>,
    /// Updated later than.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_later_than: Option<String>,
}
redacted_debug!(QueryReviewDataReqBody);

/// Response data for query review data.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct QueryReviewDataRespData {
    /// Semesters.
    #[serde(default)]
    pub semesters: Option<Vec<Semester>>,
    /// Activities.
    #[serde(default)]
    pub activities: Option<Vec<Activity>>,
    /// Indicators.
    #[serde(default)]
    pub indicators: Option<Vec<Indicator>>,
    /// Templates.
    #[serde(default)]
    pub templates: Option<Vec<Template>>,
    /// Units.
    #[serde(default)]
    pub units: Option<Vec<Unit>>,
    /// Fields.
    #[serde(default)]
    pub fields: Option<Vec<Field>>,
    /// Datas.
    #[serde(default)]
    pub datas: Option<Vec<ReviewProfile>>,
}
redacted_debug!(QueryReviewDataRespData);

/// Review detail.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ReviewDetail {
    /// Template ID.
    #[serde(default)]
    pub template_id: Option<String>,
    /// Unit ID.
    #[serde(default)]
    pub unit_id: Option<String>,
    /// Field ID.
    #[serde(default)]
    pub field_id: Option<String>,
    /// Reviewer user ID.
    #[serde(default)]
    pub reviewer_user_id: Option<User>,
    /// Submit time.
    #[serde(default)]
    pub submit_time: Option<String>,
    /// Indicator ID.
    #[serde(default)]
    pub indicator_id: Option<String>,
    /// Option ID.
    #[serde(default)]
    pub option_id: Option<String>,
    /// Score.
    #[serde(default)]
    pub score: Option<String>,
    /// Text.
    #[serde(default)]
    pub text: Option<String>,
    /// Perf coefficient result.
    #[serde(default)]
    pub perf_coefficient_result: Option<String>,
    /// Richtext.
    #[serde(default)]
    pub richtext: Option<String>,
}
redacted_debug!(ReviewDetail);

/// Review profile.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ReviewProfile {
    /// User ID.
    #[serde(default)]
    pub user_id: Option<User>,
    /// Semester ID.
    #[serde(default)]
    pub semester_id: Option<String>,
    /// Activity ID.
    #[serde(default)]
    pub activity_id: Option<String>,
    /// Stages.
    #[serde(default)]
    pub stages: Option<Vec<ReviewStage>>,
}
redacted_debug!(ReviewProfile);

/// Review stage.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ReviewStage {
    /// Stage type.
    #[serde(default)]
    pub stage_type: Option<String>,
    /// Progress.
    #[serde(default)]
    pub progress: Option<i64>,
    /// Data.
    #[serde(default)]
    pub data: Option<Vec<ReviewDetail>>,
}
redacted_debug!(ReviewStage);

/// Semester.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct Semester {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Year.
    #[serde(default)]
    pub year: Option<i64>,
    /// Type group.
    #[serde(default)]
    pub type_group: Option<String>,
    /// Type.
    #[serde(default, rename = "type")]
    pub type_: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<I18n>,
    /// Progress.
    #[serde(default)]
    pub progress: Option<String>,
    /// Start time.
    #[serde(default)]
    pub start_time: Option<String>,
    /// End time.
    #[serde(default)]
    pub end_time: Option<String>,
    /// Create time.
    #[serde(default)]
    pub create_time: Option<String>,
    /// Modify time.
    #[serde(default)]
    pub modify_time: Option<String>,
    /// Create user ID.
    #[serde(default)]
    pub create_user_id: Option<String>,
    /// Modify user ID.
    #[serde(default)]
    pub modify_user_id: Option<String>,
}
redacted_debug!(Semester);

/// Semester base info.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct SemesterBaseInfo {
    /// Semester ID.
    #[serde(default)]
    pub semester_id: Option<String>,
    /// Semester name.
    #[serde(default)]
    pub semester_name: Option<I18n>,
    /// Start time.
    #[serde(default)]
    pub start_time: Option<String>,
    /// End time.
    #[serde(default)]
    pub end_time: Option<String>,
}
redacted_debug!(SemesterBaseInfo);

/// Stage task.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct StageTask {
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Stage num lists.
    #[serde(default)]
    pub stage_num_lists: Option<Vec<StageTaskStatusNum>>,
    /// Stage task info lists.
    #[serde(default)]
    pub stage_task_info_lists: Option<Vec<StageTaskInfo>>,
}
redacted_debug!(StageTask);

/// Stage task info.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct StageTaskInfo {
    /// Stage ID.
    #[serde(default)]
    pub stage_id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<I18n>,
    /// Deadline.
    #[serde(default)]
    pub deadline: Option<String>,
    /// Need todo count.
    #[serde(default)]
    pub need_todo_count: Option<i64>,
    /// Jump URL.
    #[serde(default)]
    pub jump_url: Option<String>,
    /// Stage task status.
    #[serde(default)]
    pub stage_task_status: Option<String>,
    /// Task option ID.
    #[serde(default)]
    pub task_option_id: Option<i64>,
    /// Finished count.
    #[serde(default)]
    pub finished_count: Option<i64>,
}
redacted_debug!(StageTaskInfo);

/// Stage task status num.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct StageTaskStatusNum {
    /// Task option ID.
    #[serde(default)]
    pub task_option_id: Option<i64>,
    /// Stage num.
    #[serde(default)]
    pub stage_num: Option<i64>,
}
redacted_debug!(StageTaskStatusNum);

/// Template.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct Template {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<I18n>,
    /// Stage.
    #[serde(default)]
    pub stage: Option<String>,
}
redacted_debug!(Template);

/// Unit.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct Unit {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<I18n>,
}
redacted_debug!(Unit);

/// User.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct User {
    /// Open ID.
    #[serde(default)]
    pub open_id: Option<String>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
}
redacted_debug!(User);
impl_resp!(QueryReviewDataResp, QueryReviewDataRespData, redacted);

/// Query parameters for `semester.list`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct ListSemesterQuery {
    /// Earliest semester start in Unix milliseconds.
    pub start_time: Option<String>,
    /// Latest semester end in Unix milliseconds.
    pub end_time: Option<String>,
    /// Year.
    pub year: Option<i64>,
    /// Type group.
    pub type_group: Option<String>,
    /// Type.
    pub type_: Option<String>,
    /// User ID type.
    pub user_id_type: Option<String>,
}
redacted_debug!(ListSemesterQuery);
impl_resp!(ListSemesterResp, ListSemesterRespData, redacted);
impl_resp!(
    FindByPageStageTaskResp,
    FindByPageStageTaskRespData,
    redacted
);
impl_resp!(
    FindByUserListStageTaskResp,
    FindByUserListStageTaskRespData,
    redacted
);

/// Operations for review data.
pub struct ReviewDataResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for semester.
pub struct SemesterResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for stage task.
pub struct StageTaskResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V1<'a> {
    /// Access review data operations.
    pub fn review_data(&self) -> ReviewDataResource<'a> {
        ReviewDataResource {
            config: self.activity.config,
        }
    }

    /// Access semester operations.
    pub fn semester(&self) -> SemesterResource<'a> {
        SemesterResource {
            config: self.activity.config,
        }
    }

    /// Access stage task operations.
    pub fn stage_task(&self) -> StageTaskResource<'a> {
        StageTaskResource {
            config: self.activity.config,
        }
    }
}

impl ReviewDataResource<'_> {
    /// POST `/open-apis/performance/v1/review_datas/query`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn query(
        &self,
        user_id_type: Option<&str>,
        body: &QueryReviewDataReqBody,
        option: &RequestOption,
    ) -> Result<QueryReviewDataResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/performance/v1/review_datas/query",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_response::<QueryReviewDataRespData, QueryReviewDataResp>()
        .await
    }
}

impl SemesterResource<'_> {
    /// GET `/open-apis/performance/v1/semesters`. Requires a tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn list(
        &self,
        query: &ListSemesterQuery,
        option: &RequestOption,
    ) -> Result<ListSemesterResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/performance/v1/semesters",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("start_time", query.start_time.as_deref())
        .query("end_time", query.end_time.as_deref())
        .query("year", query.year)
        .query("type_group", query.type_group.as_deref())
        .query("type", query.type_.as_deref())
        .query("user_id_type", query.user_id_type.as_deref())
        .retry_same_request()
        .send_response::<ListSemesterRespData, ListSemesterResp>()
        .await
    }
}

impl StageTaskResource<'_> {
    /// POST `/open-apis/performance/v1/stage_tasks/find_by_page`. Requires a tenant token.
    /// Sends once without retries or redirects.
    pub async fn find_by_page(
        &self,
        user_id_type: Option<&str>,
        body: &FindByPageStageTaskReqBody,
        option: &RequestOption,
    ) -> Result<FindByPageStageTaskResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/performance/v1/stage_tasks/find_by_page",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_response::<FindByPageStageTaskRespData, FindByPageStageTaskResp>()
        .await
    }

    /// POST `/open-apis/performance/v1/stage_tasks/find_by_user_list`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn find_by_user_list(
        &self,
        user_id_type: Option<&str>,
        body: &FindByUserListStageTaskReqBody,
        option: &RequestOption,
    ) -> Result<FindByUserListStageTaskResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/performance/v1/stage_tasks/find_by_user_list",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_response::<FindByUserListStageTaskRespData, FindByUserListStageTaskResp>()
        .await
    }
}
