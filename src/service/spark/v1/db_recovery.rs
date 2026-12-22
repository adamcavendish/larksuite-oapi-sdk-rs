//! Spark database environment creation and point-in-time recovery.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use super::sensitive_response::{decode_response, invalid_response};
use super::{AppResource, SparkEnvironment};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_json};
use crate::transport::SensitiveResource;

/// Result of splitting a single database into development and online environments.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct DbDevEnvironment {
    /// Server state, for example `initialized`.
    #[serde(deserialize_with = "nonblank")]
    pub status: String,
    /// Environment names returned by Spark.
    pub environments: Option<Vec<String>>,
    /// Whether Spark copied online data into development.
    pub data_synced: Option<bool>,
}

/// A fixed recovery point shared by preview and apply.
#[must_use]
#[derive(Clone)]
pub struct DbRecoveryRequest<'a> {
    app_id: &'a str,
    target: String,
    env: Option<SparkEnvironment>,
}

impl<'a> DbRecoveryRequest<'a> {
    /// Parse a whole-second RFC 3339 instant with an explicit offset and normalize it to UTC.
    /// If no environment is set, Spark may select the online database.
    pub fn new(app_id: &'a str, target: &str) -> Result<Self, LarkError> {
        validate_path_id("app_id", app_id)?;
        let target = OffsetDateTime::parse(target, &Rfc3339)
            .ok()
            .filter(|t| t.nanosecond() == 0)
            .and_then(|t| t.checked_to_offset(UtcOffset::UTC))
            .and_then(|t| t.format(&Rfc3339).ok())
            .ok_or_else(|| {
                LarkError::IllegalParam(
                    "recovery target must be a whole-second RFC 3339 timestamp with a time zone"
                        .into(),
                )
            })?;
        Ok(Self {
            app_id,
            target,
            env: None,
        })
    }

    /// Select the database to preview or restore.
    pub fn env(mut self, env: SparkEnvironment) -> Self {
        self.env = Some(env);
        self
    }
}

/// Receipt for an asynchronous preview. Use the ID only with the preview status endpoint.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct DbRecoveryPreview {
    /// Opaque identifier returned by Spark.
    #[serde(deserialize_with = "nonblank")]
    pub preview_request_id: String,
}

impl fmt::Debug for DbRecoveryPreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DbRecoveryPreview").finish_non_exhaustive()
    }
}

/// A schema or row change in a recovery preview. One table can appear multiple times.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct DbRecoveryChange {
    /// Affected table name.
    pub table: String,
    /// Number of rows inserted, when reported.
    pub inserted: Option<u64>,
    /// Number of rows deleted, when reported.
    pub deleted: Option<u64>,
    /// Schema action, for example `restore_table` or `unavailable`.
    pub action: Option<String>,
    /// Drop time as reported by the server.
    pub dropped_at: Option<String>,
}

/// One snapshot of the recovery preview, without filtering or grouping changes.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct DbRecoveryPreviewStatus {
    /// Server state, including `success` or `failed`.
    #[serde(deserialize_with = "nonblank")]
    pub preview_status: String,
    /// Server-reported table count.
    pub tables_affected: Option<u64>,
    /// Estimated recovery duration in seconds.
    pub estimated_seconds: Option<u64>,
    /// Changes in server order. Absent while a preview is pending.
    pub changes: Option<Vec<DbRecoveryChange>>,
    /// Failure details, potentially containing private data.
    pub error_message: Option<String>,
}

impl fmt::Debug for DbRecoveryPreviewStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DbRecoveryPreviewStatus")
            .field("tables_affected", &self.tables_affected)
            .field("estimated_seconds", &self.estimated_seconds)
            .finish_non_exhaustive()
    }
}

/// Result of submitting a restore or checking the current restore for an environment.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct DbRecoveryStatus {
    /// Server state. A submission can return `no_changes` without starting a job.
    #[serde(deserialize_with = "nonblank")]
    pub status: String,
    /// Elapsed restore time in seconds.
    pub restore_time_sec: Option<u64>,
    /// Failure details, potentially containing private data.
    pub error_message: Option<String>,
}

impl fmt::Debug for DbRecoveryStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DbRecoveryStatus")
            .field("restore_time_sec", &self.restore_time_sec)
            .finish_non_exhaustive()
    }
}

fn nonblank<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let value = String::deserialize(d)?;
    if value.trim().is_empty() {
        return Err(serde::de::Error::custom("expected nonblank database field"));
    }
    Ok(value)
}

async fn send<T: DeserializeOwned>(
    request: RestRequest<'_>,
    resource: SensitiveResource,
) -> Result<T, LarkError> {
    let response = request.send_raw().await?;
    decode_response(resource, &response)?
        .ok_or_else(|| invalid_response(resource, &response, "missing database result"))
}

impl AppResource<'_> {
    /// Irreversibly split a single database into dev and online with a user token
    /// and `spark:app:write`. Set `sync_data` to copy online rows into dev.
    /// Sends once without retries or redirects.
    pub async fn create_db_dev_environment(
        &self,
        app_id: &str,
        sync_data: bool,
        option: &RequestOption,
    ) -> Result<DbDevEnvironment, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("app_id", app_id)?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/db_dev_init",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&serde_json::json!({"sync_data": sync_data}))?
        .without_replay();
        send(request, SensitiveResource::SparkDbDevInit).await
    }

    /// Submit a preview once with a user token and `spark:app:write`.
    /// Does not restore data or poll for results.
    pub async fn preview_db_recovery(
        &self,
        request: &DbRecoveryRequest<'_>,
        option: &RequestOption,
    ) -> Result<DbRecoveryPreview, LarkError> {
        self.submit_recovery(request, true, option).await
    }

    /// Overwrite the selected database with a user token and `spark:app:write`.
    /// This is irreversible. Sends once without automatic preview, retry, redirect or polling.
    pub async fn apply_db_recovery(
        &self,
        request: &DbRecoveryRequest<'_>,
        option: &RequestOption,
    ) -> Result<DbRecoveryStatus, LarkError> {
        self.submit_recovery(request, false, option).await
    }

    async fn submit_recovery<T: DeserializeOwned>(
        &self,
        request: &DbRecoveryRequest<'_>,
        dry_run: bool,
        option: &RequestOption,
    ) -> Result<T, LarkError> {
        validate_user_json(self.config, option)?;
        let submission = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/db/env_recovery",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", request.app_id)
        .query("env", request.env.map(SparkEnvironment::as_str))
        .json_body(&serde_json::json!({"target": request.target, "dry_run": dry_run}))?
        .without_replay();
        send(submission, SensitiveResource::SparkDbRecovery).await
    }

    /// Read one preview with a user token and `spark:app:write`.
    /// Use the same environment as the submission. Standard GET retries apply.
    pub async fn get_db_recovery_preview_status(
        &self,
        app_id: &str,
        preview_request_id: &str,
        env: Option<SparkEnvironment>,
        option: &RequestOption,
    ) -> Result<DbRecoveryPreviewStatus, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("app_id", app_id)?;
        if preview_request_id.trim().is_empty() {
            return Err(LarkError::IllegalParam(
                "a preview request ID is required".into(),
            ));
        }
        let request = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/db/env_recovery_diff_status",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .query("preview_request_id", preview_request_id)
        .query("env", env.map(SparkEnvironment::as_str))
        .retry_same_request();
        send(request, SensitiveResource::SparkDbRecoveryDiff).await
    }

    /// Read the environment's current restore status with a user token and
    /// `spark:app:write`. Standard GET retries apply. No preview ID is sent.
    pub async fn get_db_recovery_apply_status(
        &self,
        app_id: &str,
        env: Option<SparkEnvironment>,
        option: &RequestOption,
    ) -> Result<DbRecoveryStatus, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("app_id", app_id)?;
        let request = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/db/env_recovery_apply_status",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .query("env", env.map(SparkEnvironment::as_str))
        .retry_same_request();
        send(request, SensitiveResource::SparkDbRecoveryApply).await
    }
}
