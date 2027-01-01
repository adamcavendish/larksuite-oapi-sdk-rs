use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{DocumentId, ReceivedId};
use crate::req::RequestOption;
use crate::service::common::{EmptyResp, PageQuery, RestRequest, validate_user_or_tenant_json};

// ── Domain types ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Document {
    /// A document identifier suitable for [DocumentResource::raw_content].
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub document_id: ReceivedId<DocumentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_setting: Option<DocumentDisplaySetting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<DocumentCover>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DocumentCover {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_ratio_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset_ratio_y: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DocumentDisplaySetting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_authors: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_create_time: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_pv: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_uv: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_like_count: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_comment_count: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_related_matters: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Block {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading1: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading2: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading3: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading4: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading5: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading6: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading7: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading8: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading9: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordered: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equation: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub todo: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitable: Option<Bitable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callout: Option<Callout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_card: Option<ChatCard>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram: Option<Diagram>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divider: Option<Divider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<File>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_column: Option<GridColumn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iframe: Option<Iframe>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<Image>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isv: Option<Isv>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mindnote: Option<Mindnote>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Sheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<Table>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_cell: Option<TableCell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<View>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undefined: Option<Undefined>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_container: Option<QuoteContainer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<Task>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okr: Option<Okr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okr_objective: Option<OkrObjective>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okr_key_result: Option<OkrKeyResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okr_progress: Option<OkrProgress>,
    #[serde(default)]
    pub comment_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_ons: Option<AddOns>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jira_issue: Option<JiraIssue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wiki_catalog: Option<WikiCatalog>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<Board>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agenda: Option<Agenda>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agenda_item: Option<AgendaItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agenda_item_title: Option<AgendaItemTitle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agenda_item_content: Option<AgendaItemContent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<LinkPreview>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_synced: Option<SourceSynced>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_synced: Option<ReferenceSynced>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_page_list: Option<SubPageList>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_template: Option<AiTemplate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_base: Option<ReferenceBase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_notes_qa: Option<MeetingNotesQa>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced_block: Option<crate::JsonValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iframe_v2: Option<crate::JsonValue>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BuildingBlock {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_type: Option<String>,
}

// ── Request body types ──

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateDocumentReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateBlockReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<Block>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConvertDocumentReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchUpdateChatAnnouncementBlockReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requests: Option<Vec<UpdateBlockReqBody>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatchDeleteChatAnnouncementBlockChildrenReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_index: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateChatAnnouncementBlockChildrenReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<Block>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateDocumentBlockDescendantReqBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children_id: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descendants: Option<Vec<Block>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateTextElementsRequest {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<TextElement>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateTextStyleRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<TextStyle>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateTablePropertyRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_width: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_row: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_column: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InsertTableRowRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_index: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InsertTableColumnRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_index: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeleteTableRowsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_start_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_end_index: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeleteTableColumnsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_start_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_end_index: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MergeTableCellsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_start_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_end_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_start_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_end_index: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UnmergeTableCellsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_index: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_index: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReplaceImageRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<Caption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReplaceFileRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateGridColumnWidthRatioRequest {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub width_ratios: Vec<i32>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct UpdateBlockReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_text_elements: Option<UpdateTextElementsRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_text_style: Option<UpdateTextStyleRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_table_property: Option<UpdateTablePropertyRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert_table_row: Option<InsertTableRowRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert_table_column: Option<InsertTableColumnRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_table_rows: Option<DeleteTableRowsRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_table_columns: Option<DeleteTableColumnsRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_table_cells: Option<MergeTableCellsRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unmerge_table_cells: Option<UnmergeTableCellsRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_table_column_width: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace_image: Option<ReplaceImageRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replace_file: Option<ReplaceFileRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_grid: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add_grid_column: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_grid_column: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_grid_column_width_ratio: Option<UpdateGridColumnWidthRatioRequest>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_code_block: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_iframe: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_diagram: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_callout: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_todo: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_bitable: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_quote_container: Option<crate::JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_synced_block_source: Option<crate::JsonValue>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchUpdateBlockReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requests: Option<Vec<crate::JsonValue>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DeleteBlocksReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_index: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_index: Option<i32>,
}

// ── Response wrappers ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DocumentData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<Document>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BlockData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<Block>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BlockListData {
    #[serde(default)]
    pub items: Vec<Block>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateBlockData {
    #[serde(default)]
    pub children: Vec<Block>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_revision_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UpdateBlockData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<Block>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_revision_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BatchUpdateBlockData {
    #[serde(default)]
    pub blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_revision_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BuildingBlockData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub building_block: Option<BuildingBlock>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GetDocumentRawContentData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

impl_resp!(CreateDocumentResp, DocumentData, redacted);
impl_resp!(GetDocumentResp, DocumentData, redacted);
redacted_debug!(GetDocumentRawContentData);
impl_resp!(
    GetDocumentRawContentResp,
    GetDocumentRawContentData,
    redacted
);

impl GetDocumentRawContentResp {
    /// Extract the text, including an empty document. Missing or null fields
    /// indicate an incomplete response.
    pub fn into_content(self) -> Result<String, LarkError> {
        let data = self
            .data
            .ok_or_else(|| self.api_resp.missing_field("data"))?;
        data.content
            .ok_or_else(|| self.api_resp.missing_field("data.content"))
    }
}
impl_resp!(CreateBlockResp, CreateBlockData);
impl_resp!(GetBlockResp, BlockData);
impl_resp!(UpdateBlockResp, UpdateBlockData);
impl_resp!(BatchUpdateBlockResp, BatchUpdateBlockData);
impl_resp!(ListBlockResp, BlockListData);
impl_resp!(GetBuildingBlockResp, BuildingBlockData);

impl_resp_v2!(GetChatAnnouncementResp, GetChatAnnouncementRespData);
impl_resp_v2!(
    BatchUpdateChatAnnouncementBlockResp,
    BatchUpdateChatAnnouncementBlockRespData
);
impl_resp_v2!(
    GetChatAnnouncementBlockResp,
    GetChatAnnouncementBlockRespData
);
impl_resp_v2!(
    ListChatAnnouncementBlockResp,
    ListChatAnnouncementBlockRespData
);
impl_resp_v2!(
    BatchDeleteChatAnnouncementBlockChildrenResp,
    BatchDeleteChatAnnouncementBlockChildrenRespData
);
impl_resp_v2!(
    CreateChatAnnouncementBlockChildrenResp,
    CreateChatAnnouncementBlockChildrenRespData
);
impl_resp_v2!(
    GetChatAnnouncementBlockChildrenResp,
    GetChatAnnouncementBlockChildrenRespData
);
impl_resp_v2!(
    CreateDocumentBlockDescendantResp,
    CreateDocumentBlockDescendantRespData
);
impl_resp_v2!(ConvertDocumentResp, ConvertDocumentRespData);

#[derive(Debug, Clone, Copy)]
pub struct CreateDocumentQuery<'a> {
    pub body: &'a CreateDocumentReqBody,
}

impl<'a> CreateDocumentQuery<'a> {
    pub fn new(body: &'a CreateDocumentReqBody) -> Self {
        Self { body }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetDocumentQuery<'a> {
    pub document_id: &'a str,
}

impl<'a> GetDocumentQuery<'a> {
    pub fn new(document_id: &'a str) -> Self {
        Self { document_id }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ConvertDocumentQuery<'a> {
    pub body: &'a ConvertDocumentReqBody,
}

impl<'a> ConvertDocumentQuery<'a> {
    pub fn new(body: &'a ConvertDocumentReqBody) -> Self {
        Self { body }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetDocumentRawContentQuery<'a> {
    pub document_id: &'a DocumentId,
    pub lang: Option<i32>,
}

impl<'a> GetDocumentRawContentQuery<'a> {
    pub fn new(document_id: &'a DocumentId) -> Self {
        Self {
            document_id,
            lang: None,
        }
    }

    pub fn lang(mut self, value: impl Into<Option<i32>>) -> Self {
        self.lang = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CreateDocumentBlockQuery<'a> {
    pub document_id: &'a str,
    pub block_id: &'a str,
    pub body: &'a CreateBlockReqBody,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> CreateDocumentBlockQuery<'a> {
    pub fn new(document_id: &'a str, block_id: &'a str, body: &'a CreateBlockReqBody) -> Self {
        Self {
            document_id,
            block_id,
            body,
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetDocumentBlockQuery<'a> {
    pub document_id: &'a str,
    pub block_id: &'a str,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> GetDocumentBlockQuery<'a> {
    pub fn new(document_id: &'a str, block_id: &'a str) -> Self {
        Self {
            document_id,
            block_id,
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UpdateDocumentBlockQuery<'a> {
    pub document_id: &'a str,
    pub block_id: &'a str,
    pub body: &'a UpdateBlockReqBody,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> UpdateDocumentBlockQuery<'a> {
    pub fn new(document_id: &'a str, block_id: &'a str, body: &'a UpdateBlockReqBody) -> Self {
        Self {
            document_id,
            block_id,
            body,
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BatchUpdateDocumentBlockQuery<'a> {
    pub document_id: &'a str,
    pub body: &'a BatchUpdateBlockReqBody,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> BatchUpdateDocumentBlockQuery<'a> {
    pub fn new(document_id: &'a str, body: &'a BatchUpdateBlockReqBody) -> Self {
        Self {
            document_id,
            body,
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeleteDocumentBlockChildrenQuery<'a> {
    pub document_id: &'a str,
    pub block_id: &'a str,
    pub body: &'a DeleteBlocksReqBody,
    pub document_revision_id: Option<i64>,
}

impl<'a> DeleteDocumentBlockChildrenQuery<'a> {
    pub fn new(document_id: &'a str, block_id: &'a str, body: &'a DeleteBlocksReqBody) -> Self {
        Self {
            document_id,
            block_id,
            body,
            document_revision_id: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ListDocumentBlockQuery<'a> {
    pub document_id: &'a str,
    pub page: PageQuery<'a>,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> ListDocumentBlockQuery<'a> {
    pub fn new(document_id: &'a str) -> Self {
        Self {
            document_id,
            page: PageQuery::default(),
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ListDocumentBlockChildrenQuery<'a> {
    pub document_id: &'a str,
    pub block_id: &'a str,
    pub page: PageQuery<'a>,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> ListDocumentBlockChildrenQuery<'a> {
    pub fn new(document_id: &'a str, block_id: &'a str) -> Self {
        Self {
            document_id,
            block_id,
            page: PageQuery::default(),
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetBuildingBlockQuery<'a> {
    pub document_id: &'a str,
    pub block_id: &'a str,
}

impl<'a> GetBuildingBlockQuery<'a> {
    pub fn new(document_id: &'a str, block_id: &'a str) -> Self {
        Self {
            document_id,
            block_id,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetChatAnnouncementQuery<'a> {
    pub chat_id: &'a str,
}

impl<'a> GetChatAnnouncementQuery<'a> {
    pub fn new(chat_id: &'a str) -> Self {
        Self { chat_id }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BatchUpdateChatAnnouncementBlockQuery<'a> {
    pub chat_id: &'a str,
    pub body: &'a BatchUpdateChatAnnouncementBlockReqBody,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> BatchUpdateChatAnnouncementBlockQuery<'a> {
    pub fn new(chat_id: &'a str, body: &'a BatchUpdateChatAnnouncementBlockReqBody) -> Self {
        Self {
            chat_id,
            body,
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetChatAnnouncementBlockQuery<'a> {
    pub chat_id: &'a str,
    pub block_id: &'a str,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> GetChatAnnouncementBlockQuery<'a> {
    pub fn new(chat_id: &'a str, block_id: &'a str) -> Self {
        Self {
            chat_id,
            block_id,
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ListChatAnnouncementBlockQuery<'a> {
    pub chat_id: &'a str,
    pub page: PageQuery<'a>,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> ListChatAnnouncementBlockQuery<'a> {
    pub fn new(chat_id: &'a str) -> Self {
        Self {
            chat_id,
            page: PageQuery::default(),
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BatchDeleteChatAnnouncementBlockChildrenQuery<'a> {
    pub chat_id: &'a str,
    pub block_id: &'a str,
    pub body: &'a BatchDeleteChatAnnouncementBlockChildrenReqBody,
    pub document_revision_id: Option<i64>,
}

impl<'a> BatchDeleteChatAnnouncementBlockChildrenQuery<'a> {
    pub fn new(
        chat_id: &'a str,
        block_id: &'a str,
        body: &'a BatchDeleteChatAnnouncementBlockChildrenReqBody,
    ) -> Self {
        Self {
            chat_id,
            block_id,
            body,
            document_revision_id: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CreateChatAnnouncementBlockChildrenQuery<'a> {
    pub chat_id: &'a str,
    pub block_id: &'a str,
    pub body: &'a CreateChatAnnouncementBlockChildrenReqBody,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> CreateChatAnnouncementBlockChildrenQuery<'a> {
    pub fn new(
        chat_id: &'a str,
        block_id: &'a str,
        body: &'a CreateChatAnnouncementBlockChildrenReqBody,
    ) -> Self {
        Self {
            chat_id,
            block_id,
            body,
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GetChatAnnouncementBlockChildrenQuery<'a> {
    pub chat_id: &'a str,
    pub block_id: &'a str,
    pub page: PageQuery<'a>,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> GetChatAnnouncementBlockChildrenQuery<'a> {
    pub fn new(chat_id: &'a str, block_id: &'a str) -> Self {
        Self {
            chat_id,
            block_id,
            page: PageQuery::default(),
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CreateDocumentBlockDescendantQuery<'a> {
    pub document_id: &'a str,
    pub block_id: &'a str,
    pub body: &'a CreateDocumentBlockDescendantReqBody,
    pub document_revision_id: Option<i64>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> CreateDocumentBlockDescendantQuery<'a> {
    pub fn new(
        document_id: &'a str,
        block_id: &'a str,
        body: &'a CreateDocumentBlockDescendantReqBody,
    ) -> Self {
        Self {
            document_id,
            block_id,
            body,
            document_revision_id: None,
            user_id_type: None,
        }
    }

    pub fn document_revision_id(mut self, value: impl Into<Option<i64>>) -> Self {
        self.document_revision_id = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

// ── Generated response data ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GetChatAnnouncementRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_time: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modifier_id_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub announcement_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time_v2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_time_v2: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BatchUpdateChatAnnouncementBlockRespData {
    #[serde(default)]
    pub blocks: Vec<ResponseBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GetChatAnnouncementBlockRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<ResponseBlock>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ListChatAnnouncementBlockRespData {
    #[serde(default)]
    pub items: Vec<ResponseBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BatchDeleteChatAnnouncementBlockChildrenRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateChatAnnouncementBlockChildrenRespData {
    #[serde(default)]
    pub children: Vec<ResponseBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision_id: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GetChatAnnouncementBlockChildrenRespData {
    #[serde(default)]
    pub items: Vec<ResponseBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateDocumentBlockDescendantRespData {
    #[serde(default)]
    pub children: Vec<ResponseBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document_revision_id: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_token: Option<String>,
    #[serde(default)]
    pub block_id_relations: Vec<BlockIdRelation>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ConvertDocumentRespData {
    #[serde(default)]
    pub first_level_block_ids: Vec<String>,
    #[serde(default)]
    pub blocks: Vec<ResponseBlock>,
    #[serde(default)]
    pub block_id_to_image_urls: Vec<BlockIdToImageUrl>,
}
// ── Generated nested response models ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AddOns {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_type_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Agenda {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AgendaItem {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AgendaItemContent {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AgendaItemTitle {
    #[serde(default)]
    pub elements: Vec<AgendaTitleElement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AgendaTitleElement {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_run: Option<TextRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention_user: Option<MentionUser>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention_doc: Option<MentionDoc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<Reminder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<InlineFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undefined: Option<UndefinedElement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_block: Option<InlineBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equation: Option<Equation>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AiTemplate {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Bitable {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_type: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseBlock {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub children: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading1: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading2: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading3: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading4: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading5: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading6: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading7: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading8: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading9: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordered: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equation: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub todo: Option<Text>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitable: Option<Bitable>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub callout: Option<Callout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_card: Option<ChatCard>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram: Option<Diagram>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divider: Option<Divider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<File>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_column: Option<GridColumn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iframe: Option<Iframe>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<Image>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isv: Option<Isv>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add_ons: Option<AddOns>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mindnote: Option<Mindnote>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Sheet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<Table>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table_cell: Option<TableCell>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<View>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undefined: Option<Undefined>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_container: Option<QuoteContainer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<Task>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okr: Option<Okr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okr_objective: Option<OkrObjective>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okr_key_result: Option<OkrKeyResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okr_progress: Option<OkrProgress>,
    #[serde(default)]
    pub comment_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jira_issue: Option<JiraIssue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wiki_catalog: Option<WikiCatalog>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<Board>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agenda: Option<Agenda>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agenda_item: Option<AgendaItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agenda_item_title: Option<AgendaItemTitle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agenda_item_content: Option<AgendaItemContent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<LinkPreview>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_synced: Option<SourceSynced>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_synced: Option<ReferenceSynced>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_page_list: Option<SubPageList>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_template: Option<AiTemplate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_base: Option<ReferenceBase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_notes_qa: Option<MeetingNotesQa>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BlockIdRelation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temporary_block_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BlockIdToImageUrl {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Board {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Callout {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_color: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emoji_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Caption {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ChatCard {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Diagram {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagram_type: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Divider {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Equation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_element_style: Option<TextElementStyle>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct File {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_type: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Grid {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_size: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GridColumn {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_ratio: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Iframe {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<IframeComponent>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct IframeComponent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iframe_type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Image {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<Caption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InlineBlock {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_element_style: Option<TextElementStyle>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InlineFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_block_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_element_style: Option<TextElementStyle>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InlineLinkPreview {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_element_style: Option<TextElementStyle>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Isv {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_type_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct JiraIssue {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Link {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LinkPreview {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MeetingNotesQa {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MentionDoc {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obj_type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_element_style: Option<TextElementStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MentionUser {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_element_style: Option<TextElementStyle>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Mindnote {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ObjectiveIdWithKrId {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objective_id: Option<String>,
    #[serde(default)]
    pub kr_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Okr {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub okr_id: Option<String>,
    #[serde(default)]
    pub objectives: Vec<ObjectiveIdWithKrId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_display_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_name_zh: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_name_en: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible_setting: Option<OkrVisibleSetting>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OkrKeyResult {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kr_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidential: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_rate: Option<OkrProgressRate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Text>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OkrObjective {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objective_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidential: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_rate: Option<OkrProgressRate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<Text>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OkrProgress {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OkrProgressRate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OkrVisibleSetting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_fill_area_visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_status_visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score_visible: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Project {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct QuoteContainer {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ReferenceBase {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_mode: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ReferenceSynced {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_document_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_block_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Reminder {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_notify: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_whole_day: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expire_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_element_style: Option<TextElementStyle>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Sheet {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_size: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_size: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SourceSynced {
    #[serde(default)]
    pub elements: Vec<TextElement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SubPageList {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wiki_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Table {
    #[serde(default)]
    pub cells: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub property: Option<TableProperty>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TableCell {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TableMergeInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_span: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub col_span: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TableProperty {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_size: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_size: Option<i32>,
    #[serde(default)]
    pub column_width: Vec<i32>,
    #[serde(default)]
    pub merge_info: Vec<TableMergeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_row: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_column: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Task {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Text {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<TextStyle>,
    #[serde(default)]
    pub elements: Vec<TextElement>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextElement {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_run: Option<TextRun>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention_user: Option<MentionUser>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mention_doc: Option<MentionDoc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<Reminder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<InlineFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undefined: Option<UndefinedElement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_block: Option<InlineBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equation: Option<Equation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<InlineLinkPreview>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TextElementStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_code: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_color: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
    #[serde(default)]
    pub comment_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextRun {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_element_style: Option<TextElementStyle>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TextStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indentation_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Undefined {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UndefinedElement {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct View {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view_type: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct WikiCatalog {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wiki_token: Option<String>,
}
// ── Resources ──

pub struct DocumentResource<'a> {
    config: &'a Config,
}

impl<'a> DocumentResource<'a> {
    pub async fn create(
        &self,
        body: &CreateDocumentReqBody,
        option: &RequestOption,
    ) -> Result<CreateDocumentResp, LarkError> {
        self.create_by_query(&CreateDocumentQuery::new(body), option)
            .await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateDocumentQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateDocumentResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/docx/v1/documents",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(query.body)?
        .send_response::<DocumentData, CreateDocumentResp>()
        .await
    }

    pub async fn get(
        &self,
        document_id: &str,
        option: &RequestOption,
    ) -> Result<GetDocumentResp, LarkError> {
        self.get_by_query(&GetDocumentQuery::new(document_id), option)
            .await
    }

    pub async fn get_by_query(
        &self,
        query: &GetDocumentQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetDocumentResp, LarkError> {
        let path = format!("/open-apis/docx/v1/documents/{}", query.document_id);
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_response::<DocumentData, GetDocumentResp>()
        .await
    }

    pub async fn convert(
        &self,
        body: &ConvertDocumentReqBody,
        option: &RequestOption,
    ) -> Result<ConvertDocumentResp, LarkError> {
        self.convert_by_query(&ConvertDocumentQuery::new(body), option)
            .await
    }

    pub async fn convert_by_query(
        &self,
        query: &ConvertDocumentQuery<'_>,
        option: &RequestOption,
    ) -> Result<ConvertDocumentResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/docx/v1/documents/blocks/convert",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(query.body)?
        .send_v2_response::<ConvertDocumentRespData, ConvertDocumentResp>()
        .await
    }

    /// Read the plain text of a document with a user or tenant token.
    /// An empty document is returned as an empty string.
    pub async fn raw_content(
        &self,
        document_id: &DocumentId,
        lang: Option<i32>,
        option: &RequestOption,
    ) -> Result<String, LarkError> {
        let query = GetDocumentRawContentQuery::new(document_id).lang(lang);
        self.raw_content_by_query(&query, option).await
    }

    /// Read plain text with the supplied language selection.
    pub async fn raw_content_by_query(
        &self,
        query: &GetDocumentRawContentQuery<'_>,
        option: &RequestOption,
    ) -> Result<String, LarkError> {
        self.raw_content_response_by_query(query, option)
            .await?
            .into_content()
    }

    /// Keep the response envelope for applications that also need its headers.
    pub async fn raw_content_response_by_query(
        &self,
        query: &GetDocumentRawContentQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetDocumentRawContentResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/docx/v1/documents/:document_id/raw_content",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("document_id", query.document_id.as_str())
        .query("lang", query.lang)
        .send_response::<GetDocumentRawContentData, GetDocumentRawContentResp>()
        .await
    }
}

pub struct DocumentBlockResource<'a> {
    config: &'a Config,
}

impl<'a> DocumentBlockResource<'a> {
    pub async fn create(
        &self,
        document_id: &str,
        block_id: &str,
        body: &CreateBlockReqBody,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateBlockResp, LarkError> {
        let query = CreateDocumentBlockQuery::new(document_id, block_id, body)
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.create_by_query(&query, option).await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateDocumentBlockQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateBlockResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/documents/{}/blocks/{}/children",
            query.document_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_response::<CreateBlockData, CreateBlockResp>()
        .await
    }

    pub async fn get(
        &self,
        document_id: &str,
        block_id: &str,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetBlockResp, LarkError> {
        let query = GetDocumentBlockQuery::new(document_id, block_id)
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.get_by_query(&query, option).await
    }

    pub async fn get_by_query(
        &self,
        query: &GetDocumentBlockQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetBlockResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/documents/{}/blocks/{}",
            query.document_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .send_response::<BlockData, GetBlockResp>()
        .await
    }

    pub async fn update(
        &self,
        document_id: &str,
        block_id: &str,
        body: &UpdateBlockReqBody,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<UpdateBlockResp, LarkError> {
        let query = UpdateDocumentBlockQuery::new(document_id, block_id, body)
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.update_by_query(&query, option).await
    }

    pub async fn update_by_query(
        &self,
        query: &UpdateDocumentBlockQuery<'_>,
        option: &RequestOption,
    ) -> Result<UpdateBlockResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/documents/{}/blocks/{}",
            query.document_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_response::<UpdateBlockData, UpdateBlockResp>()
        .await
    }

    pub async fn batch_update(
        &self,
        document_id: &str,
        body: &BatchUpdateBlockReqBody,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<BatchUpdateBlockResp, LarkError> {
        let query = BatchUpdateDocumentBlockQuery::new(document_id, body)
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.batch_update_by_query(&query, option).await
    }

    pub async fn batch_update_by_query(
        &self,
        query: &BatchUpdateDocumentBlockQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchUpdateBlockResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/documents/{}/blocks/batch_update",
            query.document_id
        );
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_response::<BatchUpdateBlockData, BatchUpdateBlockResp>()
        .await
    }

    pub async fn delete(
        &self,
        document_id: &str,
        block_id: &str,
        body: &DeleteBlocksReqBody,
        document_revision_id: Option<i64>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let query = DeleteDocumentBlockChildrenQuery::new(document_id, block_id, body)
            .document_revision_id(document_revision_id);
        self.delete_by_query(&query, option).await
    }

    pub async fn delete_by_query(
        &self,
        query: &DeleteDocumentBlockChildrenQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/documents/{}/blocks/{}/children/batch_delete",
            query.document_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .json_body(query.body)?
        .send_empty()
        .await
    }

    pub async fn list(
        &self,
        document_id: &str,
        page_size: Option<i32>,
        page_token: Option<&str>,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListBlockResp, LarkError> {
        let query = ListDocumentBlockQuery::new(document_id)
            .page(PageQuery::from_parts(page_size, page_token))
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListDocumentBlockQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListBlockResp, LarkError> {
        let path = format!("/open-apis/docx/v1/documents/{}/blocks", query.document_id);
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .send_response::<BlockListData, ListBlockResp>()
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn list_children(
        &self,
        document_id: &str,
        block_id: &str,
        page_size: Option<i32>,
        page_token: Option<&str>,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListBlockResp, LarkError> {
        let query = ListDocumentBlockChildrenQuery::new(document_id, block_id)
            .page(PageQuery::from_parts(page_size, page_token))
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.list_children_by_query(&query, option).await
    }

    pub async fn list_children_by_query(
        &self,
        query: &ListDocumentBlockChildrenQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListBlockResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/documents/{}/blocks/{}/children",
            query.document_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .send_response::<BlockListData, ListBlockResp>()
        .await
    }
}

pub struct BuildingBlockResource<'a> {
    config: &'a Config,
}

impl<'a> BuildingBlockResource<'a> {
    pub async fn get(
        &self,
        document_id: &str,
        block_id: &str,
        option: &RequestOption,
    ) -> Result<GetBuildingBlockResp, LarkError> {
        self.get_by_query(&GetBuildingBlockQuery::new(document_id, block_id), option)
            .await
    }

    pub async fn get_by_query(
        &self,
        query: &GetBuildingBlockQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetBuildingBlockResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/documents/{}/building_blocks/{}",
            query.document_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_response::<BuildingBlockData, GetBuildingBlockResp>()
        .await
    }
}

pub struct ChatAnnouncementResource<'a> {
    config: &'a Config,
}

impl ChatAnnouncementResource<'_> {
    pub async fn get(
        &self,
        chat_id: &str,
        option: &RequestOption,
    ) -> Result<GetChatAnnouncementResp, LarkError> {
        self.get_by_query(&GetChatAnnouncementQuery::new(chat_id), option)
            .await
    }

    pub async fn get_by_query(
        &self,
        query: &GetChatAnnouncementQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetChatAnnouncementResp, LarkError> {
        let path = format!("/open-apis/docx/v1/chats/{}/announcement", query.chat_id);
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_v2_response::<GetChatAnnouncementRespData, GetChatAnnouncementResp>()
        .await
    }
}

pub struct ChatAnnouncementBlockResource<'a> {
    config: &'a Config,
}

impl ChatAnnouncementBlockResource<'_> {
    pub async fn batch_update(
        &self,
        chat_id: &str,
        body: &BatchUpdateChatAnnouncementBlockReqBody,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<BatchUpdateChatAnnouncementBlockResp, LarkError> {
        let query = BatchUpdateChatAnnouncementBlockQuery::new(chat_id, body)
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.batch_update_by_query(&query, option).await
    }

    pub async fn batch_update_by_query(
        &self,
        query: &BatchUpdateChatAnnouncementBlockQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchUpdateChatAnnouncementBlockResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/chats/{}/announcement/blocks/batch_update",
            query.chat_id
        );
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_v2_response::<BatchUpdateChatAnnouncementBlockRespData, BatchUpdateChatAnnouncementBlockResp>()
        .await
    }

    pub async fn get(
        &self,
        chat_id: &str,
        block_id: &str,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetChatAnnouncementBlockResp, LarkError> {
        let query = GetChatAnnouncementBlockQuery::new(chat_id, block_id)
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.get_by_query(&query, option).await
    }

    pub async fn get_by_query(
        &self,
        query: &GetChatAnnouncementBlockQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetChatAnnouncementBlockResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/chats/{}/announcement/blocks/{}",
            query.chat_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .send_v2_response::<GetChatAnnouncementBlockRespData, GetChatAnnouncementBlockResp>()
        .await
    }

    pub async fn list(
        &self,
        chat_id: &str,
        page_size: Option<i32>,
        page_token: Option<&str>,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListChatAnnouncementBlockResp, LarkError> {
        let query = ListChatAnnouncementBlockQuery::new(chat_id)
            .page(PageQuery::from_parts(page_size, page_token))
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListChatAnnouncementBlockQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListChatAnnouncementBlockResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/chats/{}/announcement/blocks",
            query.chat_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .send_v2_response::<ListChatAnnouncementBlockRespData, ListChatAnnouncementBlockResp>()
        .await
    }
}

pub struct ChatAnnouncementBlockChildrenResource<'a> {
    config: &'a Config,
}

impl ChatAnnouncementBlockChildrenResource<'_> {
    pub async fn batch_delete(
        &self,
        chat_id: &str,
        block_id: &str,
        body: &BatchDeleteChatAnnouncementBlockChildrenReqBody,
        document_revision_id: Option<i64>,
        option: &RequestOption,
    ) -> Result<BatchDeleteChatAnnouncementBlockChildrenResp, LarkError> {
        let query = BatchDeleteChatAnnouncementBlockChildrenQuery::new(chat_id, block_id, body)
            .document_revision_id(document_revision_id);
        self.batch_delete_by_query(&query, option).await
    }

    pub async fn batch_delete_by_query(
        &self,
        query: &BatchDeleteChatAnnouncementBlockChildrenQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchDeleteChatAnnouncementBlockChildrenResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/chats/{}/announcement/blocks/{}/children/batch_delete",
            query.chat_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .json_body(query.body)?
        .send_v2_response::<BatchDeleteChatAnnouncementBlockChildrenRespData, BatchDeleteChatAnnouncementBlockChildrenResp>()
        .await
    }

    pub async fn create(
        &self,
        chat_id: &str,
        block_id: &str,
        body: &CreateChatAnnouncementBlockChildrenReqBody,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateChatAnnouncementBlockChildrenResp, LarkError> {
        let query = CreateChatAnnouncementBlockChildrenQuery::new(chat_id, block_id, body)
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.create_by_query(&query, option).await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateChatAnnouncementBlockChildrenQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateChatAnnouncementBlockChildrenResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/chats/{}/announcement/blocks/{}/children",
            query.chat_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_v2_response::<CreateChatAnnouncementBlockChildrenRespData, CreateChatAnnouncementBlockChildrenResp>()
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn get(
        &self,
        chat_id: &str,
        block_id: &str,
        page_size: Option<i32>,
        page_token: Option<&str>,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetChatAnnouncementBlockChildrenResp, LarkError> {
        let query = GetChatAnnouncementBlockChildrenQuery::new(chat_id, block_id)
            .page(PageQuery::from_parts(page_size, page_token))
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.get_by_query(&query, option).await
    }

    pub async fn get_by_query(
        &self,
        query: &GetChatAnnouncementBlockChildrenQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetChatAnnouncementBlockChildrenResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/chats/{}/announcement/blocks/{}/children",
            query.chat_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .send_v2_response::<GetChatAnnouncementBlockChildrenRespData, GetChatAnnouncementBlockChildrenResp>()
        .await
    }
}

pub struct DocumentBlockDescendantResource<'a> {
    config: &'a Config,
}

impl DocumentBlockDescendantResource<'_> {
    pub async fn create(
        &self,
        document_id: &str,
        block_id: &str,
        body: &CreateDocumentBlockDescendantReqBody,
        document_revision_id: Option<i64>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateDocumentBlockDescendantResp, LarkError> {
        let query = CreateDocumentBlockDescendantQuery::new(document_id, block_id, body)
            .document_revision_id(document_revision_id)
            .user_id_type(user_id_type);
        self.create_by_query(&query, option).await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateDocumentBlockDescendantQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateDocumentBlockDescendantResp, LarkError> {
        let path = format!(
            "/open-apis/docx/v1/documents/{}/blocks/{}/descendant",
            query.document_id, query.block_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("document_revision_id", query.document_revision_id)
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_v2_response::<CreateDocumentBlockDescendantRespData, CreateDocumentBlockDescendantResp>()
        .await
    }
}

// ── Version struct ──

pub struct V1<'a> {
    pub document: DocumentResource<'a>,
    pub block: DocumentBlockResource<'a>,
    pub building_block: BuildingBlockResource<'a>,
    pub chat_announcement: ChatAnnouncementResource<'a>,
    pub chat_announcement_block: ChatAnnouncementBlockResource<'a>,
    pub chat_announcement_block_children: ChatAnnouncementBlockChildrenResource<'a>,
    pub document_block_descendant: DocumentBlockDescendantResource<'a>,
}

impl<'a> V1<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self {
            document: DocumentResource { config },
            block: DocumentBlockResource { config },
            building_block: BuildingBlockResource { config },
            chat_announcement: ChatAnnouncementResource { config },
            chat_announcement_block: ChatAnnouncementBlockResource { config },
            chat_announcement_block_children: ChatAnnouncementBlockChildrenResource { config },
            document_block_descendant: DocumentBlockDescendantResource { config },
        }
    }
}
