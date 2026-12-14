use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer};

use crate::JsonValue;

/// Metadata of a Base document, separate from an application-mode BaseApp.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BaseInfo {
    pub base_token: Option<String>,
    pub name: Option<String>,
    pub url: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

// The short and resource-specific keys can coexist. Decode them separately
// so an empty short key can fall back instead of causing a duplicate-field error.
fn schema_id(id: Option<String>, fallback: Option<String>) -> Option<String> {
    let id = [id, fallback]
        .into_iter()
        .flatten()
        .find(|id| !id.trim().is_empty())?;
    let trimmed = id.trim();
    Some(if trimmed.len() == id.len() {
        id
    } else {
        trimmed.to_owned()
    })
}

fn schema_name(name: Option<String>, fallback: Option<String>) -> Option<String> {
    name.filter(|name| !name.is_empty()).or(fallback)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(from = "TableData")]
#[non_exhaustive]
pub struct BaseTable {
    pub id: Option<String>,
    pub name: Option<String>,
    pub primary_field: Option<String>,
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Deserialize)]
struct TableData {
    id: Option<String>,
    table_id: Option<String>,
    name: Option<String>,
    table_name: Option<String>,
    primary_field: Option<String>,
    #[serde(flatten)]
    extra: BTreeMap<String, JsonValue>,
}

impl From<TableData> for BaseTable {
    fn from(data: TableData) -> Self {
        Self {
            id: schema_id(data.id, data.table_id),
            name: schema_name(data.name, data.table_name),
            primary_field: data.primary_field,
            extra: data.extra,
        }
    }
}

/// Field-specific settings are retained even for new field types.
#[derive(Debug, Clone, Deserialize)]
#[serde(from = "FieldData")]
#[non_exhaustive]
pub struct BaseField {
    pub id: Option<String>,
    pub name: Option<String>,
    pub field_type: Option<String>,
    pub description: Option<String>,
    pub multiple: Option<bool>,
    pub options: Option<Vec<FieldOption>>,
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Deserialize)]
struct FieldData {
    id: Option<String>,
    field_id: Option<String>,
    name: Option<String>,
    field_name: Option<String>,
    #[serde(rename = "type")]
    field_type: Option<String>,
    description: Option<String>,
    multiple: Option<bool>,
    options: Option<Vec<FieldOption>>,
    #[serde(flatten)]
    extra: BTreeMap<String, JsonValue>,
}

impl From<FieldData> for BaseField {
    fn from(data: FieldData) -> Self {
        Self {
            id: schema_id(data.id, data.field_id),
            name: schema_name(data.name, data.field_name),
            field_type: data.field_type,
            description: data.description,
            multiple: data.multiple,
            options: data.options,
            extra: data.extra,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FieldOption {
    pub id: Option<String>,
    pub name: Option<String>,
    pub hue: Option<String>,
    pub lightness: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ButtonRule {
    pub table_id: Option<String>,
    pub field_id: Option<String>,
    pub bound: Option<bool>,
    pub workflow_id: Option<String>,
    pub target: Option<ButtonTarget>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ButtonTarget {
    #[serde(rename = "type")]
    pub target_type: Option<String>,
    pub id: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(from = "ViewData")]
#[non_exhaustive]
pub struct BaseView {
    pub id: Option<String>,
    pub name: Option<String>,
    pub view_type: Option<String>,
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Deserialize)]
struct ViewData {
    id: Option<String>,
    view_id: Option<String>,
    name: Option<String>,
    view_name: Option<String>,
    #[serde(rename = "type")]
    view_type: Option<String>,
    #[serde(flatten)]
    extra: BTreeMap<String, JsonValue>,
}

impl From<ViewData> for BaseView {
    fn from(data: ViewData) -> Self {
        Self {
            id: schema_id(data.id, data.view_id),
            name: schema_name(data.name, data.view_name),
            view_type: data.view_type,
            extra: data.extra,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ViewOrder {
    pub field: Option<String>,
    pub desc: Option<bool>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ViewFilter {
    pub logic: Option<String>,
    /// Conditions may use object or tuple syntax and type-specific operands.
    pub conditions: Option<Vec<JsonValue>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ViewTimebar {
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub title: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ViewCard {
    pub cover_field: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

// The CLI accepts numeric totals and decimal strings. Preserve missing totals
// instead of guessing the collection size from a single page.
fn deserialize_total<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Total {
        Number(u64),
        Text(String),
    }
    match Option::<Total>::deserialize(deserializer)? {
        Some(Total::Number(total)) => Ok(Some(total)),
        Some(Total::Text(text)) => text
            .trim()
            .parse()
            .map(Some)
            .map_err(serde::de::Error::custom),
        None => Ok(None),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(from = "TablePage")]
#[non_exhaustive]
pub struct TableList {
    pub tables: Option<Vec<BaseTable>>,
    pub total: Option<u64>,
}

#[derive(Deserialize)]
struct TablePage {
    tables: Option<Vec<BaseTable>>,
    items: Option<Vec<BaseTable>>,
    #[serde(default, deserialize_with = "deserialize_total")]
    total: Option<u64>,
    #[serde(flatten)]
    single: BaseTable,
}

impl From<TablePage> for TableList {
    fn from(page: TablePage) -> Self {
        // Some responses use items or place a single table directly in data.
        let mut tables = page.tables;
        if tables.as_ref().is_none_or(Vec::is_empty) {
            tables = page.items.or(tables);
        }
        if tables.as_ref().is_none_or(Vec::is_empty) && page.single.id.is_some() {
            tables = Some(vec![page.single]);
        }
        Self {
            tables,
            total: page.total,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FieldList {
    pub fields: Option<Vec<BaseField>>,
    #[serde(default, deserialize_with = "deserialize_total")]
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FieldOptionList {
    pub options: Option<Vec<FieldOption>>,
    #[serde(default, deserialize_with = "deserialize_total")]
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ViewList {
    pub views: Option<Vec<BaseView>>,
    #[serde(default, deserialize_with = "deserialize_total")]
    pub total: Option<u64>,
}

impl_resp!(GetBaseResp, BaseInfo);
impl_resp!(ListTablesResp, TableList);
impl_resp!(GetTableResp, BaseTable);
impl_resp!(ListFieldsResp, FieldList);
impl_resp!(GetFieldResp, BaseField);
impl_resp!(SearchFieldOptionsResp, FieldOptionList);
impl_resp!(GetButtonRuleResp, ButtonRule);
impl_resp!(ListViewsResp, ViewList);
impl_resp!(GetViewResp, BaseView);
impl_resp!(GetViewFilterResp, ViewFilter);
impl_resp!(GetViewSortResp, Vec<ViewOrder>);
impl_resp!(GetViewGroupResp, Vec<ViewOrder>);
impl_resp!(GetViewTimebarResp, ViewTimebar);
impl_resp!(GetViewCardResp, ViewCard);
