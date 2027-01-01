//! Base v3 record selection, history and writes.

use std::collections::HashSet;

use super::{RecordResource, with_app_id};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_or_tenant_json};
use crate::transport::SensitiveResource;

mod sharing;
mod types;
pub use sharing::*;
pub use types::*;

const MAX_RECORDS: usize = 200;
const MAX_SELECT_FIELDS: usize = 100;

fn validate_count(name: &'static str, len: usize, max: usize) -> Result<(), LarkError> {
    if !(1..=max).contains(&len) {
        return Err(LarkError::out_of_range(
            name,
            format!("{name} must contain 1..={max} entries"),
        ));
    }
    Ok(())
}

fn validate_selection(name: &'static str, values: &[String], max: usize) -> Result<(), LarkError> {
    validate_count(name, values.len(), max)?;
    let mut seen = HashSet::with_capacity(values.len());
    if values
        .iter()
        .any(|value| value.is_empty() || !seen.insert(value))
    {
        return Err(LarkError::invalid(
            name,
            format!("{name} requires distinct nonblank values"),
        ));
    }
    Ok(())
}

fn validate_fields(fields: &RecordFields) -> Result<(), LarkError> {
    if fields.keys().any(|key| key.trim().is_empty()) {
        return Err(LarkError::missing(
            "fields",
            "field references must not be blank",
        ));
    }
    Ok(())
}

fn record_request<'a>(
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
    .sensitive(SensitiveResource::BaseRecords(path));
    for &(name, value) in params {
        validate_path_id(name, value)?;
        request = request.path_param(name, value);
    }
    Ok(request)
}

impl RecordResource<'_> {
    /// Read selected records with `base:record:read`. A single ID also uses batch_get.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::base::v3::BatchGetRecordReqBody;
    /// # async fn read(client: &LarkClient, token: &str, option: &RequestOption) -> Result<(), LarkError> {
    /// let selection = BatchGetRecordReqBody::new(["rec_a", "rec_b"]).select_fields(["Name"]);
    /// let result = client.base_v3().record.batch_get(token, "Orders", &selection, option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn batch_get(
        &self,
        base_token: &str,
        table_id: &str,
        body: &BatchGetRecordReqBody,
        option: &RequestOption,
    ) -> Result<BatchGetRecordResp, LarkError> {
        validate_selection("record_id_list", &body.record_id_list, MAX_RECORDS)?;
        if let Some(fields) = &body.select_fields {
            validate_selection("select_fields", fields, MAX_SELECT_FIELDS)?;
        }
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/records/batch_get",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .json_body(body)?
        .send_response::<BatchGetRecordRespData, BatchGetRecordResp>()
        .await
    }

    /// Read one page of a single record's change history with `base:history:read`.
    pub async fn list_history(
        &self,
        query: &ListRecordHistoryQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListRecordHistoryResp, LarkError> {
        if query.table_id.trim().is_empty() || query.record_id.trim().is_empty() {
            return Err(LarkError::missing(
                "record_id",
                "table_id and record_id are required",
            ));
        }
        if !(1..=50).contains(&query.page_size) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be in 1..=50",
            ));
        }
        if query.max_version.is_some_and(|v| v <= 0) {
            return Err(LarkError::out_of_range(
                "max_version",
                "max_version must be positive",
            ));
        }
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::GET,
            "/open-apis/base/v3/bases/:base_token/record_history",
            &[("base_token", query.base_token)],
            &option,
        )?
        .query("table_id", query.table_id)
        .query("record_id", query.record_id)
        .query("page_size", query.page_size)
        .query("max_version", query.max_version)
        .send_response::<ListRecordHistoryRespData, ListRecordHistoryResp>()
        .await
    }

    /// Create one record with `base:record:create`. Sends the field map once.
    pub async fn create(
        &self,
        base_token: &str,
        table_id: &str,
        fields: &RecordFields,
        option: &RequestOption,
    ) -> Result<CreateRecordResp, LarkError> {
        validate_fields(fields)?;
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/records",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(fields)?
        .send_response::<RecordWriteResult, CreateRecordResp>()
        .await
    }

    /// Patch only the supplied fields once with `base:record:update`.
    pub async fn update(
        &self,
        base_token: &str,
        table_id: &str,
        record_id: &str,
        fields: &RecordFields,
        option: &RequestOption,
    ) -> Result<UpdateRecordResp, LarkError> {
        validate_fields(fields)?;
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::PATCH,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/records/:record_id",
            &[
                ("base_token", base_token),
                ("table_id", table_id),
                ("record_id", record_id),
            ],
            &option,
        )?
        .without_replay()
        .json_body(fields)?
        .send_response::<RecordWriteResult, UpdateRecordResp>()
        .await
    }

    /// Create one batch with `base:record:create`. The SDK never splits or replays it.
    pub async fn batch_create(
        &self,
        base_token: &str,
        table_id: &str,
        body: &BatchCreateRecordReqBody,
        option: &RequestOption,
    ) -> Result<BatchCreateRecordResp, LarkError> {
        validate_count("create_records", body.create_records.len(), MAX_RECORDS)?;
        for fields in &body.create_records {
            validate_fields(fields)?;
        }
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/records/batch_create",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<RecordBatchResult, BatchCreateRecordResp>()
        .await
    }

    /// Submit one batch with `base:record:update`. Check ignored fields and
    /// use [Self::batch_get] if you need to confirm the resulting values.
    pub async fn batch_update(
        &self,
        base_token: &str,
        table_id: &str,
        body: &BatchUpdateRecordReqBody,
        option: &RequestOption,
    ) -> Result<BatchUpdateRecordResp, LarkError> {
        validate_count("update_records", body.update_records.len(), MAX_RECORDS)?;
        for (id, fields) in &body.update_records {
            if id.trim().is_empty() || id.trim() != id {
                return Err(LarkError::invalid(
                    "update_records",
                    "invalid update_records key",
                ));
            }
            validate_fields(fields)?;
        }
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/records/batch_update",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<BatchUpdateRecordRespData, BatchUpdateRecordResp>()
        .await
    }

    /// Send a single batch deletion with `base:record:delete`. There is no
    /// fallback to per-record deletion if the batch request fails.
    pub async fn batch_delete(
        &self,
        base_token: &str,
        table_id: &str,
        body: &BatchDeleteRecordReqBody,
        option: &RequestOption,
    ) -> Result<BatchDeleteRecordResp, LarkError> {
        validate_selection("record_id_list", &body.record_id_list, MAX_RECORDS)?;
        let option = with_app_id(self.config, option)?;
        record_request(
            self.config,
            http::Method::POST,
            "/open-apis/base/v3/bases/:base_token/tables/:table_id/records/batch_delete",
            &[("base_token", base_token), ("table_id", table_id)],
            &option,
        )?
        .without_replay()
        .json_body(body)?
        .send_response::<RecordBatchResult, BatchDeleteRecordResp>()
        .await
    }
}
