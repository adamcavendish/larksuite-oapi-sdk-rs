//! Base view lifecycle and display settings.

use serde::Serialize;

use super::{
    BaseView, ViewCard, ViewFilter, ViewOrder, ViewResource, ViewTimebar, required, schema_request,
    view_params, with_app_id,
};
use crate::service::common::EmptyResp;
use crate::{JsonValue, LarkError, RequestOption};

/// View types supported by the create endpoint. Forms use the form resource.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ViewType {
    Grid,
    Kanban,
    Gallery,
    Calendar,
    Gantt,
}

/// Create one view. Omitting the type lets Base default to a grid.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct CreateViewReqBody {
    pub name: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub view_type: Option<ViewType>,
}

impl CreateViewReqBody {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            view_type: None,
        }
    }

    pub fn view_type(mut self, view_type: ViewType) -> Self {
        self.view_type = Some(view_type);
        self
    }
}

/// How to combine conditions in a view filter.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ViewFilterLogic {
    And,
    Or,
}

/// A Base filter tuple. The operand's JSON type depends on the field and operator.
#[derive(Debug, Clone, Serialize)]
pub struct ViewFilterCondition(
    String,
    String,
    #[serde(skip_serializing_if = "Option::is_none")] Option<JsonValue>,
);

impl ViewFilterCondition {
    /// Compare a field by name or ID with a scalar, array or structured value.
    pub fn new(field: impl Into<String>, operator: impl Into<String>, value: JsonValue) -> Self {
        Self(field.into(), operator.into(), Some(value))
    }

    pub fn empty(field: impl Into<String>) -> Self {
        Self(field.into(), "empty".into(), None)
    }

    pub fn non_empty(field: impl Into<String>) -> Self {
        Self(field.into(), "non_empty".into(), None)
    }
}

/// Replace a filter. An empty conditions array clears it.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct SetViewFilterReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logic: Option<ViewFilterLogic>,
    pub conditions: Vec<ViewFilterCondition>,
}

impl SetViewFilterReqBody {
    pub fn new(conditions: impl IntoIterator<Item = ViewFilterCondition>) -> Self {
        Self {
            logic: None,
            conditions: conditions.into_iter().collect(),
        }
    }

    /// The service defaults to `and` when omitted.
    pub fn logic(mut self, logic: ViewFilterLogic) -> Self {
        self.logic = Some(logic);
        self
    }
}

/// One sort key or grouping level. A false `desc` selects ascending order.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct ViewOrderRule {
    pub field: String,
    pub desc: bool,
}

impl ViewOrderRule {
    pub fn new(field: impl Into<String>, desc: bool) -> Self {
        Self {
            field: field.into(),
            desc,
        }
    }
}

/// Up to ten sort keys in priority order. An empty list removes sorting.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct SetViewSortReqBody {
    pub sort_config: Vec<ViewOrderRule>,
}

impl SetViewSortReqBody {
    pub fn new(rules: impl IntoIterator<Item = ViewOrderRule>) -> Self {
        Self {
            sort_config: rules.into_iter().collect(),
        }
    }
}

/// Up to three grouping levels in priority order. An empty list removes grouping.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct SetViewGroupReqBody {
    pub group_config: Vec<ViewOrderRule>,
}

impl SetViewGroupReqBody {
    pub fn new(rules: impl IntoIterator<Item = ViewOrderRule>) -> Self {
        Self {
            group_config: rules.into_iter().collect(),
        }
    }
}

/// Field names or IDs for a calendar or Gantt view. Start and end refer to date fields.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct SetViewTimebarReqBody {
    pub start_time: String,
    pub end_time: String,
    pub title: String,
}

impl SetViewTimebarReqBody {
    pub fn new(
        start_time: impl Into<String>,
        end_time: impl Into<String>,
        title: impl Into<String>,
    ) -> Self {
        Self {
            start_time: start_time.into(),
            end_time: end_time.into(),
            title: title.into(),
        }
    }
}

/// Set or clear the attachment field used for gallery or kanban card covers.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct SetViewCardReqBody {
    pub cover_field: Option<String>,
}

impl SetViewCardReqBody {
    pub fn new(cover_field: impl Into<String>) -> Self {
        Self {
            cover_field: Some(cover_field.into()),
        }
    }

    /// Send an explicit JSON null to remove the cover.
    pub fn clear() -> Self {
        Self { cover_field: None }
    }
}

impl_resp!(CreateViewResp, BaseView);
impl_resp!(RenameViewResp, BaseView);
pub type DeleteViewResp = EmptyResp;
impl_resp!(SetViewFilterResp, ViewFilter);
impl_resp!(SetViewSortResp, Vec<ViewOrder>);
impl_resp!(SetViewGroupResp, Vec<ViewOrder>);
impl_resp!(SetViewTimebarResp, ViewTimebar);
impl_resp!(SetViewCardResp, ViewCard);

fn validate_order(rules: &[ViewOrderRule], max: usize) -> Result<(), LarkError> {
    if rules.len() > max {
        return Err(LarkError::out_of_range(
            "order",
            format!("expected at most {max} view order rules"),
        ));
    }
    for rule in rules {
        required("field", &rule.field)?;
    }
    Ok(())
}

impl ViewResource<'_> {
    /// Create one view using `base:view:write_only`. All view writes below use
    /// this scope and send one request without retries or redirects.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::base::v3::{CreateViewReqBody, ViewType};
    /// # async fn example(client: &LarkClient, token: &str, option: &RequestOption) -> Result<(), LarkError> {
    /// let body = CreateViewReqBody::new("Schedule").view_type(ViewType::Gantt);
    /// let view = client.base_v3().view.create(token, "Tasks", &body, option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn create(
        &self,
        base_token: &str,
        table_id: &str,
        body: &CreateViewReqBody,
        option: &RequestOption,
    ) -> Result<CreateViewResp, LarkError> {
        required("name", &body.name)?;
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<BaseView, CreateViewResp>()
        .await
    }

    /// Change only the name of the specified view.
    pub async fn rename(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<RenameViewResp, LarkError> {
        required("name", name)?;
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::PATCH,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .without_replay()
        .json_body(&serde_json::json!({"name": name}))?
        .send_response::<BaseView, RenameViewResp>()
        .await
    }

    /// Delete the view without deleting its table's records.
    pub async fn delete(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteViewResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::DELETE,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .without_replay()
        .send_empty()
        .await
    }

    /// Replace all filter conditions. An empty list clears the filter.
    pub async fn set_filter(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        body: &SetViewFilterReqBody,
        option: &RequestOption,
    ) -> Result<SetViewFilterResp, LarkError> {
        for ViewFilterCondition(field, operator, value) in &body.conditions {
            required("field", field)?;
            required("operator", operator)?;
            if matches!(operator.as_str(), "empty" | "non_empty") && value.is_some() {
                return Err(LarkError::conflict(
                    "operand",
                    "empty and non_empty take no operand",
                ));
            }
        }
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::PUT,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/filter",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<ViewFilter, SetViewFilterResp>()
        .await
    }

    /// Replace up to ten sort keys and return them in service order.
    pub async fn set_sort(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        body: &SetViewSortReqBody,
        option: &RequestOption,
    ) -> Result<SetViewSortResp, LarkError> {
        validate_order(&body.sort_config, 10)?;
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::PUT,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/sort",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<Vec<ViewOrder>, SetViewSortResp>()
        .await
    }

    /// Replace up to three grouping levels and return them in service order.
    pub async fn set_group(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        body: &SetViewGroupReqBody,
        option: &RequestOption,
    ) -> Result<SetViewGroupResp, LarkError> {
        validate_order(&body.group_config, 3)?;
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::PUT,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/group",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<Vec<ViewOrder>, SetViewGroupResp>()
        .await
    }

    /// Bind the start, end and title fields of a calendar or Gantt view.
    pub async fn set_timebar(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        body: &SetViewTimebarReqBody,
        option: &RequestOption,
    ) -> Result<SetViewTimebarResp, LarkError> {
        required("start_time", &body.start_time)?;
        required("end_time", &body.end_time)?;
        required("title", &body.title)?;
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::PUT,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/timebar",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<ViewTimebar, SetViewTimebarResp>()
        .await
    }

    /// Set the cover field, or use [SetViewCardReqBody::clear] to remove it.
    pub async fn set_card(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        body: &SetViewCardReqBody,
        option: &RequestOption,
    ) -> Result<SetViewCardResp, LarkError> {
        if let Some(field) = &body.cover_field {
            required("cover_field", field)?;
        }
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::PUT,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/card",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<ViewCard, SetViewCardResp>()
        .await
    }
}
