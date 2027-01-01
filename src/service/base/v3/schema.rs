//! Manage Base documents, sidebar blocks, tables, fields and views.

use super::{V3, ViewResource, with_app_id};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};
use crate::transport::SensitiveResource;

mod bases;
mod roles;
mod table_copy;
mod table_writes;
mod types;
mod view_writes;
pub use bases::*;
pub use roles::*;
pub use table_copy::*;
pub use table_writes::*;
pub use types::*;
pub use view_writes::*;

fn required(name: &'static str, value: &str) -> Result<(), LarkError> {
    if value.trim().is_empty() {
        return Err(LarkError::missing(
            name,
            format!("{name} must not be blank"),
        ));
    }
    Ok(())
}

/// A single offset-based page. Defaults depend on the collection:
/// 300 tables or fields, 100 views, or 30 select options.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct SchemaPage {
    pub offset: u32,
    pub limit: Option<u32>,
}

impl SchemaPage {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn offset(mut self, offset: u32) -> Self {
        self.offset = offset;
        self
    }

    /// Use 1–300 for tables or fields and 1–200 for views or select options.
    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }

    fn checked_limit(self, default: u32, max: u32) -> Result<u32, LarkError> {
        let limit = self.limit.unwrap_or(default);
        if !(1..=max).contains(&limit) {
            return Err(LarkError::out_of_range(
                "limit",
                format!("limit must be in 1..={max}"),
            ));
        }
        Ok(limit)
    }
}

fn schema_request<'a>(
    config: &'a Config,
    method: http::Method,
    path: &'static str,
    params: &[(&'static str, &str)],
    option: &'a RequestOption,
) -> Result<RestRequest<'a>, LarkError> {
    validate_user_or_tenant_json(config, option)?;
    let mut request = RestRequest::new(
        config,
        method,
        path,
        vec![AccessTokenType::User, AccessTokenType::Tenant],
        option,
    )
    .sensitive(SensitiveResource::BaseSchema(path));
    for &(key, value) in params {
        validate_path_id(key, value)?;
        request = request.path_param(key, value);
    }
    // Some reads also use POST. Writes opt out of replay at the call site.
    Ok(request)
}

/// Data tables in a Base document.
pub struct TableResource<'a> {
    config: &'a Config,
}

/// Field metadata, select options and button bindings.
pub struct FieldResource<'a> {
    config: &'a Config,
}

impl<'a> V3<'a> {
    /// Access the tables of a Base document.
    pub fn table(&self) -> TableResource<'a> {
        TableResource {
            config: self.view.config,
        }
    }

    /// Access field definitions and their settings.
    pub fn field(&self) -> FieldResource<'a> {
        FieldResource {
            config: self.view.config,
        }
    }

    /// Get Base metadata using `base:app:read`.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::base::v3::SchemaPage;
    /// # async fn example(client: &LarkClient, token: &str, option: &RequestOption) -> Result<(), LarkError> {
    /// let base = client.base_v3();
    /// let info = base.get(token, option).await?;
    /// let page = SchemaPage::new().limit(50);
    /// let tables = base.table().list(token, page, option).await?;
    /// let fields = base.field().list(token, "tbl_example", page, option).await?;
    /// let views = base.view.list(token, "tbl_example", page, option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn get(
        &self,
        base_token: &str,
        option: &RequestOption,
    ) -> Result<GetBaseResp, LarkError> {
        if base_token == "templates" {
            return Err(LarkError::unsupported(
                "template",
                "reserved Base template route",
            ));
        }
        let option = with_app_id(self.view.config, option)?;
        schema_request(
            self.view.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token",
            &[("base_token", base_token)],
            &option,
        )?
        .send_response::<BaseInfo, GetBaseResp>()
        .await
    }
}

impl TableResource<'_> {
    /// List one page of tables using `base:table:read`.
    pub async fn list(
        &self,
        base_token: &str,
        page: SchemaPage,
        option: &RequestOption,
    ) -> Result<ListTablesResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables",
            &[("base_token", base_token)],
            &option,
        )?
        .query("offset", page.offset)
        .query("limit", page.checked_limit(300, 300)?)
        .send_response::<TableList, ListTablesResp>()
        .await
    }

    /// Read the table itself, without fetching fields or views.
    pub async fn get(
        &self,
        base_token: &str,
        table_id: &str,
        option: &RequestOption,
    ) -> Result<GetTableResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .send_response::<BaseTable, GetTableResp>()
        .await
    }
}

fn field_params<'a>(
    base_token: &'a str,
    table_id: &'a str,
    field_id: &'a str,
) -> [(&'static str, &'a str); 3] {
    [
        ("base_token", base_token),
        ("table_id", table_id),
        ("field_id", field_id),
    ]
}

impl FieldResource<'_> {
    /// List one page of fields using `base:field:read`.
    pub async fn list(
        &self,
        base_token: &str,
        table_id: &str,
        page: SchemaPage,
        option: &RequestOption,
    ) -> Result<ListFieldsResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/fields",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .query("offset", page.offset)
        .query("limit", page.checked_limit(300, 300)?)
        .send_response::<FieldList, ListFieldsResp>()
        .await
    }

    /// Read a field by ID or name.
    pub async fn get(
        &self,
        base_token: &str,
        table_id: &str,
        field_id: &str,
        option: &RequestOption,
    ) -> Result<GetFieldResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/fields/:field_id",
            &field_params(base_token, table_id, field_id),
            &option,
        )?
        .send_response::<BaseField, GetFieldResp>()
        .await
    }

    /// Search single- or multi-select options. A blank query lists all options one page at a time.
    pub async fn search_options(
        &self,
        base_token: &str,
        table_id: &str,
        field_id: &str,
        query: Option<&str>,
        page: SchemaPage,
        option: &RequestOption,
    ) -> Result<SearchFieldOptionsResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/fields/:field_id/options",
            &field_params(base_token, table_id, field_id),
            &option,
        )?
        .query("offset", page.offset)
        .query("limit", page.checked_limit(30, 200)?)
        .query("query", query.map(str::trim).filter(|s| !s.is_empty()))
        .send_response::<FieldOptionList, SearchFieldOptionsResp>()
        .await
    }

    /// Read a button binding with a canonical field ID. Resolve names with [Self::get] first.
    pub async fn get_button_rule(
        &self,
        base_token: &str,
        table_id: &str,
        field_id: &str,
        option: &RequestOption,
    ) -> Result<GetButtonRuleResp, LarkError> {
        if !field_id.starts_with("fld") {
            return Err(LarkError::missing(
                "field_id",
                "a canonical field ID is required",
            ));
        }
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/fields/:field_id/button_rule",
            &field_params(base_token, table_id, field_id),
            &option,
        )?
        .send_response::<ButtonRule, GetButtonRuleResp>()
        .await
    }
}

fn view_params<'a>(
    base_token: &'a str,
    table_id: &'a str,
    view_id: &'a str,
) -> [(&'static str, &'a str); 3] {
    [
        ("base_token", base_token),
        ("table_id", table_id),
        ("view_id", view_id),
    ]
}

impl ViewResource<'_> {
    /// List one page of views using `base:view:read`.
    pub async fn list(
        &self,
        base_token: &str,
        table_id: &str,
        page: SchemaPage,
        option: &RequestOption,
    ) -> Result<ListViewsResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .query("offset", page.offset)
        .query("limit", page.checked_limit(100, 200)?)
        .send_response::<ViewList, ListViewsResp>()
        .await
    }

    /// Read a view by ID or name.
    pub async fn get(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        option: &RequestOption,
    ) -> Result<GetViewResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .send_response::<BaseView, GetViewResp>()
        .await
    }

    /// Read the filter, preserving the service's condition format.
    pub async fn get_filter(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        option: &RequestOption,
    ) -> Result<GetViewFilterResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/filter",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .send_response::<ViewFilter, GetViewFilterResp>()
        .await
    }

    /// Read sort priority in service order.
    pub async fn get_sort(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        option: &RequestOption,
    ) -> Result<GetViewSortResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/sort",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .send_response::<Vec<ViewOrder>, GetViewSortResp>()
        .await
    }

    /// Read grouping levels in service order.
    pub async fn get_group(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        option: &RequestOption,
    ) -> Result<GetViewGroupResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/group",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .send_response::<Vec<ViewOrder>, GetViewGroupResp>()
        .await
    }

    /// Read the fields used by the timeline.
    pub async fn get_timebar(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        option: &RequestOption,
    ) -> Result<GetViewTimebarResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/timebar",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .send_response::<ViewTimebar, GetViewTimebarResp>()
        .await
    }

    /// Read card display settings.
    pub async fn get_card(
        &self,
        base_token: &str,
        table_id: &str,
        view_id: &str,
        option: &RequestOption,
    ) -> Result<GetViewCardResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/views/:view_id/card",
            &view_params(base_token, table_id, view_id),
            &option,
        )?
        .send_response::<ViewCard, GetViewCardResp>()
        .await
    }
}
