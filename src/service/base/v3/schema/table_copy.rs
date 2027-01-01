//! Copy a table within a Base and inspect an asynchronous copy task.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{BaseTable, TableResource, required, schema_request, with_app_id};
use crate::{JsonValue, LarkError, RequestOption};

const MAX_TASK_ID_BYTES: usize = 1024;

/// Include records only when explicitly requested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum TableCopyRange {
    Schema,
    All,
}

/// Destination name and contents of a new table in the same Base.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct CopyTableReqBody {
    pub name: String,
    pub range: TableCopyRange,
}

impl CopyTableReqBody {
    /// Copy the schema only. Choose [TableCopyRange::All] to include records.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            range: TableCopyRange::Schema,
        }
    }

    pub fn range(mut self, range: TableCopyRange) -> Self {
        self.range = range;
        self
    }
}

/// Copy progress. Task failures arrive as platform errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
#[non_exhaustive]
pub enum TableCopyState {
    Init,
    Process,
    Success,
}

impl TryFrom<String> for TableCopyState {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.trim().to_ascii_lowercase().as_str() {
            "init" => Ok(Self::Init),
            "process" => Ok(Self::Process),
            "success" => Ok(Self::Success),
            _ => Err("invalid table copy state"),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CopyTableRespData {
    pub table: BaseTable,
    pub state: TableCopyState,
    /// An immediately successful copy may have no task ID, even for [TableCopyRange::All].
    pub task_id: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct GetTableCopyStatusRespData {
    pub table_id: String,
    pub state: TableCopyState,
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

impl_resp!(CopyTableResp, CopyTableRespData);
impl_resp!(GetTableCopyStatusResp, GetTableCopyStatusRespData);

impl TableResource<'_> {
    /// Submit one copy using `base:table:create`. Never resubmits or polls.
    /// Check the destination before retrying a submission with an unknown outcome.
    pub async fn copy(
        &self,
        base_token: &str,
        table_id: &str,
        body: &CopyTableReqBody,
        option: &RequestOption,
    ) -> Result<CopyTableResp, LarkError> {
        required("target table name", &body.name)?;
        let option = with_app_id(self.config, option)?;
        let mut response = schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/copy",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<CopyTableRespData, CopyTableResp>()
        .await?;

        let data = response
            .data
            .as_mut()
            .ok_or_else(|| response.api_resp.missing_field("data"))?;
        if data.table.id.is_none() {
            return Err(response.api_resp.missing_field("data.table.id"));
        }
        data.task_id = data
            .task_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_owned);
        if data
            .task_id
            .as_ref()
            .is_some_and(|id| id.len() > MAX_TASK_ID_BYTES)
        {
            return Err(response
                .api_resp
                .invalid_field("data.task_id", crate::ResponseFieldFailure::Invalid));
        }
        if data.state != TableCopyState::Success {
            if body.range == TableCopyRange::Schema {
                return Err(response
                    .api_resp
                    .invalid_field("data.state", crate::ResponseFieldFailure::Conflict));
            }
            if data.task_id.is_none() {
                return Err(response.api_resp.missing_field("data.task_id"));
            }
        }
        Ok(response)
    }

    /// Read progress using `base:table:create` and the identity that submitted
    /// the copy. This read follows the client's retry policy and never polls.
    pub async fn get_copy_status(
        &self,
        base_token: &str,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<GetTableCopyStatusResp, LarkError> {
        required("task_id", task_id)?;
        if task_id.len() > MAX_TASK_ID_BYTES {
            return Err(LarkError::out_of_range(
                "task_id",
                "task_id exceeds 1024 bytes",
            ));
        }
        let option = with_app_id(self.config, option)?;
        let mut response = schema_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/copy_table_state",
            &[("base_token", base_token)],
            &option,
        )?
        .json_body(&serde_json::json!({"task_id": task_id}))?
        .send_response::<GetTableCopyStatusRespData, GetTableCopyStatusResp>()
        .await?;

        let Some(data) = response
            .data
            .as_mut()
            .filter(|d| !d.table_id.trim().is_empty())
        else {
            return Err(response.api_resp.missing_field("data.table_id"));
        };
        data.table_id = data.table_id.trim().to_owned();
        Ok(response)
    }
}
