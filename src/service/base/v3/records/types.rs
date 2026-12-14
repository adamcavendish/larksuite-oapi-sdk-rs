use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::JsonValue;

/// A map from field names or IDs to Base cell values. A JSON null clears a
/// cell where supported. An omitted key leaves that cell unchanged on update.
pub type RecordFields = BTreeMap<String, JsonValue>;

fn selection(values: impl IntoIterator<Item = impl AsRef<str>>) -> Vec<String> {
    values
        .into_iter()
        .map(|v| v.as_ref().trim().to_owned())
        .collect()
}

/// Select 1–200 distinct records, optionally projecting 1–100 fields.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct BatchGetRecordReqBody {
    pub(super) record_id_list: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) select_fields: Option<Vec<String>>,
}

impl BatchGetRecordReqBody {
    pub fn new(record_ids: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self {
            record_id_list: selection(record_ids),
            select_fields: None,
        }
    }

    pub fn select_fields(mut self, fields: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.select_fields = Some(selection(fields));
        self
    }
}

/// Create 1–200 rows in one request, preserving input order.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct BatchCreateRecordReqBody {
    pub create_records: Vec<RecordFields>,
}

impl BatchCreateRecordReqBody {
    pub fn new(records: impl IntoIterator<Item = RecordFields>) -> Self {
        Self {
            create_records: records.into_iter().collect(),
        }
    }
}

/// Map 1–200 record IDs to their individual patches.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct BatchUpdateRecordReqBody {
    pub update_records: BTreeMap<String, RecordFields>,
}

impl BatchUpdateRecordReqBody {
    pub fn new(records: BTreeMap<String, RecordFields>) -> Self {
        Self {
            update_records: records,
        }
    }
}

/// Delete 1–200 distinct records. Single-record deletion uses the same request.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct BatchDeleteRecordReqBody {
    pub(super) record_id_list: Vec<String>,
}

impl BatchDeleteRecordReqBody {
    pub fn new(record_ids: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self {
            record_id_list: selection(record_ids),
        }
    }
}

/// A page of changes to one record. The first request omits the version.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListRecordHistoryQuery<'a> {
    pub base_token: &'a str,
    pub table_id: &'a str,
    pub record_id: &'a str,
    pub page_size: u32,
    pub max_version: Option<i64>,
}

impl<'a> ListRecordHistoryQuery<'a> {
    pub fn new(base_token: &'a str, table_id: &'a str, record_id: &'a str) -> Self {
        Self {
            base_token,
            table_id,
            record_id,
            page_size: 30,
            max_version: None,
        }
    }

    /// Request 1–50 changes. The default is 30.
    pub fn page_size(mut self, size: u32) -> Self {
        self.page_size = size;
        self
    }

    /// Continue with a positive version returned by the previous page.
    pub fn max_version(mut self, version: i64) -> Self {
        self.max_version = Some(version);
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct IgnoredRecordField {
    pub id: Option<String>,
    pub name: Option<String>,
    pub reason: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

/// The service's ordered matrix. Row and column positions refer to the
/// returned record IDs and fields, which can differ from the input selection.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BatchGetRecordRespData {
    pub record_id_list: Option<Vec<String>>,
    pub fields: Option<Vec<String>>,
    pub field_id_list: Option<Vec<String>>,
    pub field_type_list: Option<Vec<String>>,
    pub data: Option<Vec<Vec<JsonValue>>>,
    pub timezone: Option<String>,
    pub rev: Option<i64>,
    pub record_not_found: Option<Vec<String>>,
    pub ignored_fields: Option<Vec<IgnoredRecordField>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

/// Metadata returned after creating or updating one record.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RecordWriteResult {
    pub record_id: Option<String>,
    pub fields: Option<RecordFields>,
    pub ignored_fields: Option<Vec<IgnoredRecordField>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

/// IDs reported by the server for a batch create or delete.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RecordBatchResult {
    pub record_id_list: Option<Vec<String>>,
    pub ignored_fields: Option<Vec<IgnoredRecordField>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

/// A successful batch update does not confirm that each record ID exists.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BatchUpdateRecordRespData {
    pub ignored_fields: Option<Vec<IgnoredRecordField>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ListRecordHistoryRespData {
    pub items: Option<Vec<RecordHistoryEntry>>,
    pub has_more: Option<bool>,
    pub next_max_version: Option<i64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

impl ListRecordHistoryRespData {
    /// A usable cursor only when the service explicitly reports another page.
    pub fn next_max_version(&self) -> Option<i64> {
        self.next_max_version
            .filter(|v| self.has_more == Some(true) && *v > 0)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RecordHistoryEntry {
    pub version: Option<i64>,
    pub activity_type: Option<String>,
    pub operator: Option<String>,
    /// Unix timestamp in seconds.
    pub create_time: Option<i64>,
    pub field_changes: Option<Vec<RecordFieldChange>>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RecordFieldChange {
    pub field_id: Option<String>,
    pub field_name: Option<String>,
    pub field_type: Option<String>,
    /// A missing value is distinct from an explicit JSON null.
    #[serde(default, deserialize_with = "present_cell")]
    pub before: Option<JsonValue>,
    #[serde(default, deserialize_with = "present_cell")]
    pub after: Option<JsonValue>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

fn present_cell<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<JsonValue>, D::Error> {
    JsonValue::deserialize(deserializer).map(Some)
}

impl_resp!(BatchGetRecordResp, BatchGetRecordRespData);
impl_resp!(ListRecordHistoryResp, ListRecordHistoryRespData);
impl_resp!(CreateRecordResp, RecordWriteResult);
impl_resp!(UpdateRecordResp, RecordWriteResult);
impl_resp!(BatchCreateRecordResp, RecordBatchResult);
impl_resp!(BatchUpdateRecordResp, BatchUpdateRecordRespData);
impl_resp!(BatchDeleteRecordResp, RecordBatchResult);
