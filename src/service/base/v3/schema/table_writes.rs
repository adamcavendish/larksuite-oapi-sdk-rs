//! Base v3 table and field definitions and button workflow bindings.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    BaseField, BaseTable, ButtonRule, FieldResource, TableResource, field_params, required,
    schema_request, with_app_id,
};
use crate::service::common::EmptyResp;
use crate::{JsonValue, LarkError, RequestOption};

/// A static select option. The service assigns its ID.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct FieldOptionDefinition {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lightness: Option<String>,
}

impl FieldOptionDefinition {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            hue: None,
            lightness: None,
        }
    }

    pub fn hue(mut self, hue: impl Into<String>) -> Self {
        self.hue = Some(hue.into());
        self
    }

    pub fn lightness(mut self, lightness: impl Into<String>) -> Self {
        self.lightness = Some(lightness.into());
        self
    }
}

/// A complete writable field definition for table creation, field creation or replacement.
/// Type-specific properties such as `style` and `expression` sit alongside `name` and `type`.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct FieldDefinition {
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiple: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<FieldOptionDefinition>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<JsonValue>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

impl FieldDefinition {
    pub fn new(name: impl Into<String>, field_type: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            field_type: field_type.into(),
            description: None,
            multiple: None,
            options: None,
            default_value: None,
            extra: BTreeMap::new(),
        }
    }

    /// Define a button. Bind its workflow separately with [FieldResource::bind_button_rule].
    pub fn button(name: impl Into<String>, title: impl Into<String>) -> Self {
        Self::new(name, "button").setting(
            "button_config",
            serde_json::json!({"title": title.into()}).into(),
        )
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn multiple(mut self, multiple: bool) -> Self {
        self.multiple = Some(multiple);
        self
    }

    pub fn options(mut self, options: impl IntoIterator<Item = FieldOptionDefinition>) -> Self {
        self.options = Some(options.into_iter().collect());
        self
    }

    /// Set the default using a cell value, such as an array of static select names.
    pub fn default_value(mut self, value: JsonValue) -> Self {
        self.default_value = Some(value);
        self
    }

    /// Send an explicit JSON null to remove the existing default.
    pub fn clear_default_value(self) -> Self {
        self.default_value(JsonValue::default())
    }

    /// Supply a type-specific property without wrapping it in a `property` object.
    pub fn setting(mut self, key: impl Into<String>, value: JsonValue) -> Self {
        self.extra.insert(key.into(), value);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        required("field name", &self.name)?;
        required("field type", &self.field_type)?;
        for key in self.extra.keys() {
            required("field setting name", key)?;
            if matches!(
                key.as_str(),
                "name"
                    | "type"
                    | "description"
                    | "multiple"
                    | "options"
                    | "default_value"
                    | "workflow_id"
            ) {
                return Err(LarkError::unsupported(
                    "setting",
                    "reserved field setting name",
                ));
            }
        }
        if self.extra.contains_key("dynamic_options_source")
            && (self.options.is_some() || self.default_value.is_some())
        {
            return Err(LarkError::conflict(
                "dynamic_options",
                "dynamic options cannot have static options or a default",
            ));
        }
        if let Some(options) = &self.options {
            if options.len() > 10_000 {
                return Err(LarkError::out_of_range(
                    "options",
                    "expected at most 10000 select options",
                ));
            }
            for option in options {
                required("option name", &option.name)?;
            }
        }
        if self.field_type == "button" {
            let title = self
                .extra
                .get("button_config")
                .and_then(|config| config.get("title"))
                .and_then(|s| s.as_str());
            required("button_config.title", title.unwrap_or_default())?;
        }
        Ok(())
    }
}

/// Create a table with an explicit, ordered schema. The first field is primary.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct CreateTableReqBody {
    pub name: String,
    pub fields: Vec<FieldDefinition>,
}

impl CreateTableReqBody {
    pub fn new(name: impl Into<String>, fields: impl IntoIterator<Item = FieldDefinition>) -> Self {
        Self {
            name: name.into(),
            fields: fields.into_iter().collect(),
        }
    }
}

/// Table metadata and any fields returned inline by the create endpoint.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateTableRespData {
    #[serde(flatten)]
    pub table: BaseTable,
    pub fields: Option<Vec<BaseField>>,
}

impl_resp!(CreateTableResp, CreateTableRespData);
impl_resp!(RenameTableResp, BaseTable);
pub type DeleteTableResp = EmptyResp;
impl_resp!(CreateFieldResp, BaseField);
impl_resp!(UpdateFieldResp, BaseField);
pub type DeleteFieldResp = EmptyResp;
impl_resp!(SetButtonRuleResp, ButtonRule);

impl TableResource<'_> {
    /// Create one table and its initial fields in one POST. The SDK requires
    /// at least one field and never creates views implicitly.
    pub async fn create(
        &self,
        base_token: &str,
        body: &CreateTableReqBody,
        option: &RequestOption,
    ) -> Result<CreateTableResp, LarkError> {
        required("table name", &body.name)?;
        if body.fields.is_empty() {
            return Err(LarkError::missing("fields", "an initial field is required"));
        }
        for field in &body.fields {
            field.validate()?;
        }
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables",
            &[("base_token", base_token)],
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<CreateTableRespData, CreateTableResp>()
        .await
    }

    /// Rename one table using `base:table:update`.
    pub async fn rename(
        &self,
        base_token: &str,
        table_id: &str,
        name: &str,
        option: &RequestOption,
    ) -> Result<RenameTableResp, LarkError> {
        required("table name", name)?;
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::PATCH,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(&serde_json::json!({"name": name}))?
        .send_response::<BaseTable, RenameTableResp>()
        .await
    }

    /// Delete the table and its data using `base:table:delete`.
    pub async fn delete(
        &self,
        base_token: &str,
        table_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteTableResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::DELETE,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .send_empty()
        .await
    }
}

impl FieldResource<'_> {
    /// Create one field using `base:field:create`. Each call is independent.
    pub async fn create(
        &self,
        base_token: &str,
        table_id: &str,
        field: &FieldDefinition,
        option: &RequestOption,
    ) -> Result<CreateFieldResp, LarkError> {
        field.validate()?;
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/fields",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(field)?
        .send_response::<BaseField, CreateFieldResp>()
        .await
    }

    /// Replace the complete writable definition using `base:field:update`.
    /// Include every setting to retain. Type changes can affect existing data.
    pub async fn update(
        &self,
        base_token: &str,
        table_id: &str,
        field_id: &str,
        field: &FieldDefinition,
        option: &RequestOption,
    ) -> Result<UpdateFieldResp, LarkError> {
        field.validate()?;
        if field.extra.contains_key("dynamic_options_source") {
            return Err(LarkError::unsupported(
                "dynamic_options_source",
                "dynamic_options_source is only supported at creation",
            ));
        }
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::PUT,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/fields/:field_id",
            &field_params(base_token, table_id, field_id),
            &option,
        )?
        .without_replay()
        .json_body(field)?
        .send_response::<BaseField, UpdateFieldResp>()
        .await
    }

    /// Delete one field and its values using `base:field:delete`.
    pub async fn delete(
        &self,
        base_token: &str,
        table_id: &str,
        field_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteFieldResp, LarkError> {
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::DELETE,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/fields/:field_id",
            &field_params(base_token, table_id, field_id),
            &option,
        )?
        .without_replay()
        .send_empty()
        .await
    }

    /// Bind a button's canonical field ID to a public workflow ID without
    /// enabling the workflow. Resolve a field name with [Self::get] first.
    pub async fn bind_button_rule(
        &self,
        base_token: &str,
        table_id: &str,
        field_id: &str,
        workflow_id: &str,
        option: &RequestOption,
    ) -> Result<SetButtonRuleResp, LarkError> {
        let workflow_id = workflow_id.trim();
        if !valid_id(workflow_id, "wkf") {
            return Err(LarkError::missing(
                "workflow_id",
                "a public workflow ID is required",
            ));
        }
        self.write_button_rule(base_token, table_id, field_id, workflow_id, option)
            .await
    }

    /// Remove the binding only. Both the field and the workflow remain in place.
    pub async fn unbind_button_rule(
        &self,
        base_token: &str,
        table_id: &str,
        field_id: &str,
        option: &RequestOption,
    ) -> Result<SetButtonRuleResp, LarkError> {
        self.write_button_rule(base_token, table_id, field_id, "", option)
            .await
    }

    async fn write_button_rule(
        &self,
        base_token: &str,
        table_id: &str,
        field_id: &str,
        workflow_id: &str,
        option: &RequestOption,
    ) -> Result<SetButtonRuleResp, LarkError> {
        if !valid_id(field_id, "fld") {
            return Err(LarkError::missing(
                "field_id",
                "a canonical field ID is required",
            ));
        }
        let option = with_app_id(self.config, option)?;
        schema_request(
            self.config,
            http::Method::PUT,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/fields/:field_id/button_rule",
            &field_params(base_token, table_id, field_id),
            &option,
        )?
        .without_replay()
        .json_body(&serde_json::json!({"workflow_id": workflow_id}))?
        .send_response::<ButtonRule, SetButtonRuleResp>()
        .await
    }
}

fn valid_id(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix)
        .is_some_and(|suffix| !suffix.is_empty() && !suffix.contains(char::is_whitespace))
}
