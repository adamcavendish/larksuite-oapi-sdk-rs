use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{EmptyResp, PageQuery, RestRequest};

// ── Domain types ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Acl {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "type")]
    pub type_: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct I18nMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zh_cn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub en_us: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ja_jp: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SchemaFieldAnswerOption {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_searchable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_returnable: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SchemaSearchOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_semantic_match: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_exact_match: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_prefix_match: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_number_suffix_match: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_camel_match: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SchemaDisplayFieldMapping {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_field: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimeRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DocFilter {
    #[serde(default)]
    pub creator_ids: Vec<String>,
    #[serde(default)]
    pub doc_types: Vec<String>,
    #[serde(default)]
    pub folder_tokens: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_title: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_time: Option<TimeRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time: Option<TimeRange>,
    #[serde(default)]
    pub chat_ids: Vec<String>,
    #[serde(default)]
    pub sharer_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_comment: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_edit_time: Option<TimeRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_comment_time: Option<TimeRange>,
    #[serde(default)]
    pub original_creator_ids: Vec<String>,
    /// Restrict results to these document security label IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secure_label_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WikiFilter {
    #[serde(default)]
    pub creator_ids: Vec<String>,
    #[serde(default)]
    pub doc_types: Vec<String>,
    #[serde(default)]
    pub space_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_title: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_time: Option<TimeRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time: Option<TimeRange>,
    #[serde(default)]
    pub chat_ids: Vec<String>,
    #[serde(default)]
    pub sharer_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_comment: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_edit_time: Option<TimeRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_comment_time: Option<TimeRange>,
    #[serde(default)]
    pub original_creator_ids: Vec<String>,
    /// Restrict results to these document security label IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secure_label_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DocMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_types: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_cross_tenant: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_open_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_user_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_info: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DocResUnit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_highlighted: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_highlighted: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_meta: Option<DocMeta>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DataSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_exceed_quota: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub searchable_fields: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub i18n_name: Option<I18nMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub i18n_description: Option<I18nMeta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DataRecord {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acl: Option<Vec<Acl>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<DataRecordMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structured_data: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<DataRecordContent>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataRecordMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_time: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataRecordContent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_data: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Schema {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub properties: Option<Vec<SchemaProperty>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<SchemaDisplay>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SchemaProperty {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_searchable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_sortable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_returnable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_primary_key: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_filterable: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer_option: Option<SchemaFieldAnswerOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_options: Option<SchemaSearchOptions>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SchemaDisplay {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields_mapping: Option<Vec<SchemaDisplayFieldMapping>>,
}

// ── Request body types ──

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateDataSourceReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub searchable_fields: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_name: Option<I18nMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_description: Option<I18nMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PatchDataSourceReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_name: Option<I18nMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_description: Option<I18nMeta>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateDataRecordReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acl: Option<Vec<Acl>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<DataRecordMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structured_data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<DataRecordContent>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SearchMessageReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chat_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_chatter_filter_by_member_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_create_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_create_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub with_url: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_size: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SearchAppReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_size: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateSchemaReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub properties: Option<Vec<SchemaProperty>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<SchemaDisplay>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PatchSchemaReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display: Option<SchemaDisplay>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub properties: Option<Vec<SchemaProperty>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SearchDocWikiReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc_filter: Option<DocFilter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wiki_filter: Option<WikiFilter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_size: Option<i32>,
}

// ── Response wrappers ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DataSourceData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_source: Option<DataSource>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DataSourceListData {
    #[serde(default)]
    pub items: Vec<DataSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DataRecordData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<DataRecord>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SearchMessageData {
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SearchAppData {
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SchemaData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<Schema>,
}

impl_resp!(CreateDataSourceResp, DataSourceData);
impl_resp!(GetDataSourceResp, DataSourceData);
impl_resp!(PatchDataSourceResp, DataSourceData);
impl_resp!(ListDataSourceResp, DataSourceListData);
impl_resp!(CreateDataRecordResp, DataRecordData);
impl_resp!(GetDataRecordResp, DataRecordData);
impl_resp!(SearchMessageResp, SearchMessageData);
impl_resp!(SearchAppResp, SearchAppData);
impl_resp!(CreateSchemaResp, SchemaData);
impl_resp!(GetSchemaResp, SchemaData);
impl_resp!(PatchSchemaResp, SchemaData);

#[derive(Debug, Clone, Copy)]
pub struct CreateDataSourceQuery<'a> {
    pub body: &'a CreateDataSourceReqBody,
}

impl<'a> CreateDataSourceQuery<'a> {
    pub fn new(body: &'a CreateDataSourceReqBody) -> Self {
        Self { body }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetDataSourceQuery<'a> {
    pub data_source_id: &'a str,
}

impl<'a> GetDataSourceQuery<'a> {
    pub fn new(data_source_id: &'a str) -> Self {
        Self { data_source_id }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PatchDataSourceQuery<'a> {
    pub data_source_id: &'a str,
    pub body: &'a PatchDataSourceReqBody,
}

impl<'a> PatchDataSourceQuery<'a> {
    pub fn new(data_source_id: &'a str, body: &'a PatchDataSourceReqBody) -> Self {
        Self {
            data_source_id,
            body,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeleteDataSourceQuery<'a> {
    pub data_source_id: &'a str,
}

impl<'a> DeleteDataSourceQuery<'a> {
    pub fn new(data_source_id: &'a str) -> Self {
        Self { data_source_id }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ListDataSourceQuery<'a> {
    pub view: Option<&'a str>,
    pub page: PageQuery<'a>,
}

impl<'a> ListDataSourceQuery<'a> {
    pub fn new() -> Self {
        Self {
            view: None,
            page: PageQuery::default(),
        }
    }

    pub fn view(mut self, view: impl Into<Option<&'a str>>) -> Self {
        self.view = view.into();
        self
    }

    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }
}

impl<'a> Default for ListDataSourceQuery<'a> {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CreateDataRecordQuery<'a> {
    pub data_source_id: &'a str,
    pub body: &'a CreateDataRecordReqBody,
}

impl<'a> CreateDataRecordQuery<'a> {
    pub fn new(data_source_id: &'a str, body: &'a CreateDataRecordReqBody) -> Self {
        Self {
            data_source_id,
            body,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetDataRecordQuery<'a> {
    pub data_source_id: &'a str,
    pub item_id: &'a str,
}

impl<'a> GetDataRecordQuery<'a> {
    pub fn new(data_source_id: &'a str, item_id: &'a str) -> Self {
        Self {
            data_source_id,
            item_id,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeleteDataRecordQuery<'a> {
    pub data_source_id: &'a str,
    pub item_id: &'a str,
}

impl<'a> DeleteDataRecordQuery<'a> {
    pub fn new(data_source_id: &'a str, item_id: &'a str) -> Self {
        Self {
            data_source_id,
            item_id,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CreateMessageSearchQuery<'a> {
    pub body: &'a SearchMessageReqBody,
    pub user_id_type: Option<&'a str>,
}

impl<'a> CreateMessageSearchQuery<'a> {
    pub fn new(body: &'a SearchMessageReqBody) -> Self {
        Self {
            body,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, user_id_type: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = user_id_type.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CreateAppSearchQuery<'a> {
    pub body: &'a SearchAppReqBody,
    pub user_id_type: Option<&'a str>,
}

impl<'a> CreateAppSearchQuery<'a> {
    pub fn new(body: &'a SearchAppReqBody) -> Self {
        Self {
            body,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, user_id_type: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = user_id_type.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SearchDocWikiQuery<'a> {
    pub body: &'a SearchDocWikiReqBody,
}

impl<'a> SearchDocWikiQuery<'a> {
    pub fn new(body: &'a SearchDocWikiReqBody) -> Self {
        Self { body }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CreateDataSourceSchemaQuery<'a> {
    pub data_source_id: &'a str,
    pub body: &'a CreateSchemaReqBody,
}

impl<'a> CreateDataSourceSchemaQuery<'a> {
    pub fn new(data_source_id: &'a str, body: &'a CreateSchemaReqBody) -> Self {
        Self {
            data_source_id,
            body,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetDataSourceSchemaQuery<'a> {
    pub data_source_id: &'a str,
    pub schema_id: &'a str,
}

impl<'a> GetDataSourceSchemaQuery<'a> {
    pub fn new(data_source_id: &'a str, schema_id: &'a str) -> Self {
        Self {
            data_source_id,
            schema_id,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PatchDataSourceSchemaQuery<'a> {
    pub data_source_id: &'a str,
    pub schema_id: &'a str,
    pub body: &'a PatchSchemaReqBody,
}

impl<'a> PatchDataSourceSchemaQuery<'a> {
    pub fn new(data_source_id: &'a str, schema_id: &'a str, body: &'a PatchSchemaReqBody) -> Self {
        Self {
            data_source_id,
            schema_id,
            body,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeleteDataSourceSchemaQuery<'a> {
    pub data_source_id: &'a str,
    pub schema_id: &'a str,
}

impl<'a> DeleteDataSourceSchemaQuery<'a> {
    pub fn new(data_source_id: &'a str, schema_id: &'a str) -> Self {
        Self {
            data_source_id,
            schema_id,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CreateSchemaQuery<'a> {
    pub body: &'a CreateSchemaReqBody,
}

impl<'a> CreateSchemaQuery<'a> {
    pub fn new(body: &'a CreateSchemaReqBody) -> Self {
        Self { body }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeleteSchemaQuery<'a> {
    pub schema_id: &'a str,
}

impl<'a> DeleteSchemaQuery<'a> {
    pub fn new(schema_id: &'a str) -> Self {
        Self { schema_id }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetSchemaQuery<'a> {
    pub schema_id: &'a str,
}

impl<'a> GetSchemaQuery<'a> {
    pub fn new(schema_id: &'a str) -> Self {
        Self { schema_id }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PatchSchemaQuery<'a> {
    pub schema_id: &'a str,
    pub body: &'a PatchSchemaReqBody,
}

impl<'a> PatchSchemaQuery<'a> {
    pub fn new(schema_id: &'a str, body: &'a PatchSchemaReqBody) -> Self {
        Self { schema_id, body }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SearchDocWikiData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
    #[serde(default)]
    pub res_units: Vec<DocResUnit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
}

impl_resp!(SearchDocWikiResp, SearchDocWikiData);

// ── Resources ──

pub struct DataSourceResource<'a> {
    config: &'a Config,
}

impl<'a> DataSourceResource<'a> {
    pub async fn create(
        &self,
        body: &CreateDataSourceReqBody,
        option: &RequestOption,
    ) -> Result<CreateDataSourceResp, LarkError> {
        self.create_by_query(&CreateDataSourceQuery::new(body), option)
            .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateDataSourceQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateDataSourceResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/search/v2/data_sources",
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<DataSourceData, CreateDataSourceResp>()
        .await
    }

    pub async fn get(
        &self,
        data_source_id: &str,
        option: &RequestOption,
    ) -> Result<GetDataSourceResp, LarkError> {
        self.get_by_query(&GetDataSourceQuery::new(data_source_id), option)
            .await
    }

    pub async fn get_by_query(
        &self,
        query: &GetDataSourceQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetDataSourceResp, LarkError> {
        let path = format!("/open-apis/search/v2/data_sources/{}", query.data_source_id);
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_response::<DataSourceData, GetDataSourceResp>()
        .await
    }

    pub async fn patch(
        &self,
        data_source_id: &str,
        body: &PatchDataSourceReqBody,
        option: &RequestOption,
    ) -> Result<PatchDataSourceResp, LarkError> {
        self.patch_by_query(&PatchDataSourceQuery::new(data_source_id, body), option)
            .await
    }

    pub async fn patch_by_query(
        &self,
        query: &PatchDataSourceQuery<'_>,
        option: &RequestOption,
    ) -> Result<PatchDataSourceResp, LarkError> {
        let path = format!("/open-apis/search/v2/data_sources/{}", query.data_source_id);
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<DataSourceData, PatchDataSourceResp>()
        .await
    }

    pub async fn delete(
        &self,
        data_source_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.delete_by_query(&DeleteDataSourceQuery::new(data_source_id), option)
            .await
    }

    pub async fn delete_by_query(
        &self,
        query: &DeleteDataSourceQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/search/v2/data_sources/{}", query.data_source_id);
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn list(
        &self,
        view: Option<&str>,
        page_size: Option<i32>,
        page_token: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListDataSourceResp, LarkError> {
        let query = ListDataSourceQuery::new()
            .view(view)
            .page(PageQuery::from_parts(page_size, page_token));
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListDataSourceQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListDataSourceResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/search/v2/data_sources",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("view", query.view)
        .page_query(query.page)
        .send_response::<DataSourceListData, ListDataSourceResp>()
        .await
    }
}

pub struct DataRecordResource<'a> {
    config: &'a Config,
}

impl<'a> DataRecordResource<'a> {
    pub async fn create(
        &self,
        data_source_id: &str,
        body: &CreateDataRecordReqBody,
        option: &RequestOption,
    ) -> Result<CreateDataRecordResp, LarkError> {
        self.create_by_query(&CreateDataRecordQuery::new(data_source_id, body), option)
            .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateDataRecordQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateDataRecordResp, LarkError> {
        let path = format!(
            "/open-apis/search/v2/data_sources/{}/items",
            query.data_source_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<DataRecordData, CreateDataRecordResp>()
        .await
    }

    pub async fn get(
        &self,
        data_source_id: &str,
        item_id: &str,
        option: &RequestOption,
    ) -> Result<GetDataRecordResp, LarkError> {
        self.get_by_query(&GetDataRecordQuery::new(data_source_id, item_id), option)
            .await
    }

    pub async fn get_by_query(
        &self,
        query: &GetDataRecordQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetDataRecordResp, LarkError> {
        let path = format!(
            "/open-apis/search/v2/data_sources/{}/items/{}",
            query.data_source_id, query.item_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_response::<DataRecordData, GetDataRecordResp>()
        .await
    }

    pub async fn delete(
        &self,
        data_source_id: &str,
        item_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.delete_by_query(&DeleteDataRecordQuery::new(data_source_id, item_id), option)
            .await
    }

    pub async fn delete_by_query(
        &self,
        query: &DeleteDataRecordQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/search/v2/data_sources/{}/items/{}",
            query.data_source_id, query.item_id
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }
}

pub struct MessageSearchResource<'a> {
    config: &'a Config,
}

impl<'a> MessageSearchResource<'a> {
    pub async fn create(
        &self,
        body: &SearchMessageReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<SearchMessageResp, LarkError> {
        self.create_by_query(
            &CreateMessageSearchQuery::new(body).user_id_type(user_id_type),
            option,
        )
        .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateMessageSearchQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchMessageResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/search/v2/message",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_response::<SearchMessageData, SearchMessageResp>()
        .await
    }
}

pub struct AppSearchResource<'a> {
    config: &'a Config,
}

impl<'a> AppSearchResource<'a> {
    pub async fn create(
        &self,
        body: &SearchAppReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<SearchAppResp, LarkError> {
        self.create_by_query(
            &CreateAppSearchQuery::new(body).user_id_type(user_id_type),
            option,
        )
        .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateAppSearchQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchAppResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/search/v2/app",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_response::<SearchAppData, SearchAppResp>()
        .await
    }
}

pub struct DataSourceSchemaResource<'a> {
    config: &'a Config,
}

impl<'a> DataSourceSchemaResource<'a> {
    pub async fn create(
        &self,
        data_source_id: &str,
        body: &CreateSchemaReqBody,
        option: &RequestOption,
    ) -> Result<CreateSchemaResp, LarkError> {
        self.create_by_query(
            &CreateDataSourceSchemaQuery::new(data_source_id, body),
            option,
        )
        .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateDataSourceSchemaQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateSchemaResp, LarkError> {
        let path = format!(
            "/open-apis/search/v2/data_sources/{}/schemas",
            query.data_source_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<SchemaData, CreateSchemaResp>()
        .await
    }

    pub async fn get(
        &self,
        data_source_id: &str,
        schema_id: &str,
        option: &RequestOption,
    ) -> Result<GetSchemaResp, LarkError> {
        self.get_by_query(
            &GetDataSourceSchemaQuery::new(data_source_id, schema_id),
            option,
        )
        .await
    }

    pub async fn get_by_query(
        &self,
        query: &GetDataSourceSchemaQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetSchemaResp, LarkError> {
        let path = format!(
            "/open-apis/search/v2/data_sources/{}/schemas/{}",
            query.data_source_id, query.schema_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_response::<SchemaData, GetSchemaResp>()
        .await
    }

    pub async fn patch(
        &self,
        data_source_id: &str,
        schema_id: &str,
        body: &PatchSchemaReqBody,
        option: &RequestOption,
    ) -> Result<PatchSchemaResp, LarkError> {
        self.patch_by_query(
            &PatchDataSourceSchemaQuery::new(data_source_id, schema_id, body),
            option,
        )
        .await
    }

    pub async fn patch_by_query(
        &self,
        query: &PatchDataSourceSchemaQuery<'_>,
        option: &RequestOption,
    ) -> Result<PatchSchemaResp, LarkError> {
        let path = format!(
            "/open-apis/search/v2/data_sources/{}/schemas/{}",
            query.data_source_id, query.schema_id
        );
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<SchemaData, PatchSchemaResp>()
        .await
    }

    pub async fn delete(
        &self,
        data_source_id: &str,
        schema_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.delete_by_query(
            &DeleteDataSourceSchemaQuery::new(data_source_id, schema_id),
            option,
        )
        .await
    }

    pub async fn delete_by_query(
        &self,
        query: &DeleteDataSourceSchemaQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/search/v2/data_sources/{}/schemas/{}",
            query.data_source_id, query.schema_id
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }
}

pub struct SchemaResource<'a> {
    config: &'a Config,
}

impl<'a> SchemaResource<'a> {
    pub async fn create(
        &self,
        body: &CreateSchemaReqBody,
        option: &RequestOption,
    ) -> Result<CreateSchemaResp, LarkError> {
        self.create_by_query(&CreateSchemaQuery::new(body), option)
            .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateSchemaQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateSchemaResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/search/v2/schemas",
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<SchemaData, CreateSchemaResp>()
        .await
    }

    pub async fn delete(
        &self,
        schema_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.delete_by_query(&DeleteSchemaQuery::new(schema_id), option)
            .await
    }

    pub async fn delete_by_query(
        &self,
        query: &DeleteSchemaQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/search/v2/schemas/{}", query.schema_id);
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn get(
        &self,
        schema_id: &str,
        option: &RequestOption,
    ) -> Result<GetSchemaResp, LarkError> {
        self.get_by_query(&GetSchemaQuery::new(schema_id), option)
            .await
    }

    pub async fn get_by_query(
        &self,
        query: &GetSchemaQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetSchemaResp, LarkError> {
        let path = format!("/open-apis/search/v2/schemas/{}", query.schema_id);
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_response::<SchemaData, GetSchemaResp>()
        .await
    }

    pub async fn patch(
        &self,
        schema_id: &str,
        body: &PatchSchemaReqBody,
        option: &RequestOption,
    ) -> Result<PatchSchemaResp, LarkError> {
        self.patch_by_query(&PatchSchemaQuery::new(schema_id, body), option)
            .await
    }

    pub async fn patch_by_query(
        &self,
        query: &PatchSchemaQuery<'_>,
        option: &RequestOption,
    ) -> Result<PatchSchemaResp, LarkError> {
        let path = format!("/open-apis/search/v2/schemas/{}", query.schema_id);
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<SchemaData, PatchSchemaResp>()
        .await
    }
}

// ── Version struct ──

pub struct DocWikiResource<'a> {
    config: &'a Config,
}

impl<'a> DocWikiResource<'a> {
    pub async fn search(
        &self,
        body: &SearchDocWikiReqBody,
        option: &RequestOption,
    ) -> Result<SearchDocWikiResp, LarkError> {
        self.search_by_query(&SearchDocWikiQuery::new(body), option)
            .await
    }

    pub async fn search_by_query(
        &self,
        query: &SearchDocWikiQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchDocWikiResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/search/v2/doc_wiki/search",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<SearchDocWikiData, SearchDocWikiResp>()
        .await
    }
}

pub struct V2<'a> {
    pub data_source: DataSourceResource<'a>,
    pub data_record: DataRecordResource<'a>,
    pub message: MessageSearchResource<'a>,
    pub app: AppSearchResource<'a>,
    pub schema: SchemaResource<'a>,
    pub data_source_schema: DataSourceSchemaResource<'a>,
    pub doc_wiki: DocWikiResource<'a>,
}

impl<'a> V2<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self {
            data_source: DataSourceResource { config },
            data_record: DataRecordResource { config },
            message: MessageSearchResource { config },
            app: AppSearchResource { config },
            schema: SchemaResource { config },
            data_source_schema: DataSourceSchemaResource { config },
            doc_wiki: DocWikiResource { config },
        }
    }
}
