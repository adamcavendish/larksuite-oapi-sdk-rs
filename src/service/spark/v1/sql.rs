use serde::Deserialize;

use super::sensitive_response::required_segment;
use super::{AppResource, require_app_user};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::RestRequest;
use crate::transport::SensitiveResource;

/// SQL to execute against a Spark app's database.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct SparkSqlRequest<'a> {
    pub app_id: &'a str,
    pub sql: &'a str,
    pub env: Option<&'a str>,
    pub transactional: Option<bool>,
}

impl<'a> SparkSqlRequest<'a> {
    pub fn new(app_id: &'a str, sql: &'a str) -> Self {
        Self {
            app_id,
            sql,
            env: None,
            transactional: None,
        }
    }

    /// Select `dev` or `online`. Omit to let Spark select the environment.
    pub fn env(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.env = value.into();
        self
    }

    /// Choose whether Spark wraps execution in a transaction. Omit to use the server default.
    pub fn transactional(mut self, value: impl Into<Option<bool>>) -> Self {
        self.transactional = value.into();
        self
    }
}

/// The result string returned by Spark. Some commands return an empty result.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkSqlResult {
    pub result: Option<String>,
}

impl SparkSqlResult {
    /// Decode the result string without discarding it. An absent or empty string
    /// returns `Ok(None)`. An unrecognized result format returns a decoding error.
    ///
    /// In the structured format, an `ERROR` statement can appear after earlier
    /// statements even when the top-level API call succeeds.
    pub fn statements(&self) -> Result<Option<SparkSqlStatements>, LarkError> {
        self.result
            .as_deref()
            .filter(|result| !result.is_empty())
            .map(serde_json::from_str)
            .transpose()
            .map_err(LarkError::from)
    }
}

/// Statement results in execution order, using the format returned by Spark.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum SparkSqlStatements {
    Structured(Vec<SparkSqlStatement>),
    /// One string per statement. Legacy results do not provide statement types
    /// or affected row counts.
    Legacy(Vec<String>),
}

/// One statement's result in the structured format.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkSqlStatement {
    pub sql_type: String,
    /// The original statement payload, such as JSON rows or an error object.
    pub data: Option<String>,
    pub record_count: Option<u64>,
    pub affected_rows: Option<u64>,
}

impl_resp!(SparkSqlResp, SparkSqlResult);

impl AppResource<'_> {
    /// Execute SQL with a user access token and the `spark:app:write` scope.
    ///
    /// The SDK sends the operation once. After an ambiguous transport failure,
    /// verify the database state before submitting the SQL again.
    pub async fn execute_sql(
        &self,
        request: &SparkSqlRequest<'_>,
        option: &RequestOption,
    ) -> Result<SparkSqlResp, LarkError> {
        require_app_user(option)?;
        let app_id = required_segment("app_id", request.app_id)?;
        if request.sql.trim().is_empty() {
            return Err(LarkError::IllegalParam("sql is required".into()));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/sql_commands",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .sensitive(SensitiveResource::SqlCommands)
        .path_param("app_id", app_id)
        .query("env", request.env)
        .query("transactional", request.transactional)
        .json_body(&serde_json::json!({ "sql": request.sql }))?
        .send_response::<SparkSqlResult, SparkSqlResp>()
        .await
    }
}
