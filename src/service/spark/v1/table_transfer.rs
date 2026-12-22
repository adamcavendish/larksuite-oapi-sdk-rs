//! Spark database table file transfers.

use serde::Deserialize;

use super::sensitive_response::{invalid_response, required_segment};
use super::{AppTableResource, SparkEnvironment, require_app_user};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::{FormDataBuilder, RequestOption};
use crate::service::common::{
    DownloadResp, DownloadStreamResp, RestRequest, validate_authorization, validate_user_json,
};
use crate::transport::SensitiveResource;

const MAX_BYTES: usize = 1024 * 1024;
const MAX_ROWS: u32 = 5000;

/// Output format of a Spark database table export.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SparkTableExportFormat {
    /// Comma-separated values.
    Csv,
    /// JSON records.
    Json,
    /// SQL statements. The file import endpoint only accepts CSV and JSON.
    Sql,
}

impl SparkTableExportFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Sql => "sql",
        }
    }
}

fn environment(env: SparkEnvironment) -> &'static str {
    match env {
        SparkEnvironment::Dev => "dev",
        SparkEnvironment::Online => "online",
    }
}

/// Select one table for [AppTableResource::export_data].
#[derive(Clone, Copy)]
#[must_use]
pub struct SparkTableExportQuery<'a> {
    app_id: &'a str,
    table: &'a str,
    env: Option<SparkEnvironment>,
    format: SparkTableExportFormat,
    limit: u32,
}

impl<'a> SparkTableExportQuery<'a> {
    /// Request CSV with a limit of 5,000 rows in the server-selected environment.
    pub fn new(app_id: &'a str, table: &'a str) -> Self {
        Self {
            app_id,
            table,
            env: None,
            format: SparkTableExportFormat::Csv,
            limit: MAX_ROWS,
        }
    }

    /// Select the source environment explicitly.
    pub fn env(mut self, env: SparkEnvironment) -> Self {
        self.env = Some(env);
        self
    }

    /// Select CSV, JSON or SQL output.
    pub fn format(mut self, format: SparkTableExportFormat) -> Self {
        self.format = format;
        self
    }

    /// Request at most this many rows, from 1 to 5,000 inclusive.
    pub fn limit(mut self, rows: u32) -> Self {
        self.limit = rows;
        self
    }
}

/// A CSV or JSON file and its explicit destination table.
#[must_use]
pub struct SparkTableImportRequest<'a> {
    app_id: &'a str,
    table: &'a str,
    env: Option<SparkEnvironment>,
    file_name: &'a str,
    data: Vec<u8>,
}

impl<'a> SparkTableImportRequest<'a> {
    /// Pass a bare file name with a .csv or .json extension and at most 1 MiB of data.
    /// Without an explicit environment Spark may select the published database.
    pub fn new(app_id: &'a str, table: &'a str, file_name: &'a str, data: Vec<u8>) -> Self {
        Self {
            app_id,
            table,
            env: None,
            file_name,
            data,
        }
    }

    /// Select the destination environment explicitly.
    pub fn env(mut self, env: SparkEnvironment) -> Self {
        self.env = Some(env);
        self
    }
}

/// Import outcome reported by Spark.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkTableImportResult {
    /// Destination table returned by the server.
    pub table: Option<String>,
    /// Imported row count. A missing count is unknown.
    pub rows: Option<u64>,
}

impl_resp!(SparkTableImportResp, SparkTableImportResult);

fn table_name(table: &str) -> Result<&str, LarkError> {
    let table = table.trim();
    if table.is_empty() {
        return Err(LarkError::IllegalParam("a table name is required".into()));
    }
    Ok(table)
}

fn validate_file(name: &str, size: usize) -> Result<(), LarkError> {
    if size > MAX_BYTES {
        return Err(LarkError::IllegalParam(
            "Spark table import exceeds 1 MiB".into(),
        ));
    }
    if name.contains(['/', '\\', '"'])
        || name.contains(char::is_control)
        || !name.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.trim().is_empty()
                && (ext.eq_ignore_ascii_case("csv") || ext.eq_ignore_ascii_case("json"))
        })
    {
        return Err(LarkError::IllegalParam(
            "expected a bare CSV or JSON file name".into(),
        ));
    }
    Ok(())
}

impl AppTableResource<'_> {
    /// Export up to 1 MiB with a user token and `spark:app:read`.
    ///
    /// Retries the same GET under the client's retry policy. Returns the complete
    /// file without querying a row count or writing to disk. Treat the optional
    /// server-provided filename as untrusted.
    pub async fn export_data(
        &self,
        query: &SparkTableExportQuery<'_>,
        option: &RequestOption,
    ) -> Result<DownloadResp, LarkError> {
        require_app_user(option)?;
        validate_authorization(self.config, option)?;
        let app_id = required_segment("app_id", query.app_id)?;
        let table = table_name(query.table)?;
        if !(1..=MAX_ROWS).contains(&query.limit) {
            return Err(LarkError::IllegalParam(
                "expected a row limit of 1 to 5000".into(),
            ));
        }
        let download = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/db/data_export",
            vec![AccessTokenType::User],
            option,
        )
        .retry_same_request()
        .path_param("app_id", app_id)
        .query("table", table)
        .query("env", query.env.map(environment))
        .query("format", query.format.as_str())
        .query("limit", query.limit)
        .download_stream_with_error_limit(Some(MAX_BYTES + 1))
        .await?;
        read_export(download).await
    }

    /// Import one CSV or JSON file with a user token and `spark:app:write`.
    ///
    /// Spark parses the bytes using the file extension. This write is sent once,
    /// without retries or redirects. Check the destination after an ambiguous failure.
    pub async fn import_data(
        &self,
        request: SparkTableImportRequest<'_>,
        option: &RequestOption,
    ) -> Result<SparkTableImportResp, LarkError> {
        validate_user_json(self.config, option)?;
        let app_id = required_segment("app_id", request.app_id)?;
        let table = table_name(request.table)?;
        validate_file(request.file_name, request.data.len())?;
        let fields = FormDataBuilder::new()
            .field("file_name", request.file_name)
            .file("file", request.file_name, request.data, None::<String>)
            .build();
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/db/data_import",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .path_param("app_id", app_id)
        .query("table", table)
        .query("env", request.env.map(environment))
        .file_upload()
        .form_body(fields)
        .send_response::<SparkTableImportResult, SparkTableImportResp>()
        .await
    }
}

async fn read_export(download: DownloadStreamResp) -> Result<DownloadResp, LarkError> {
    let resource = SensitiveResource::SparkTableExport;
    let DownloadStreamResp {
        mut api_resp,
        mut body,
        file_name,
        ..
    } = download;
    // The transport replays buffered non-2xx JSON through the stream as well.
    api_resp.raw_body.clear();
    while let Some(chunk) = body
        .next_chunk()
        .await
        .map_err(|_| resource.body_error(&api_resp))?
    {
        if chunk.len() > MAX_BYTES - api_resp.raw_body.len() {
            return Err(invalid_response(resource, &api_resp, "file exceeds 1 MiB"));
        }
        api_resp.raw_body.extend_from_slice(&chunk);
    }
    // A gateway may send a business error with HTTP 200 and a file media type.
    // Check only top-level objects, leaving JSON arrays and other file bytes intact.
    if api_resp.raw_body.trim_ascii_start().starts_with(b"{")
        && let Err(error @ LarkError::Api(_)) = api_resp.decode_json::<serde::de::IgnoredAny>()
    {
        return Err(resource.redact_error(&api_resp, error));
    }
    if api_resp.status_code != 200 {
        return Err(invalid_response(
            resource,
            &api_resp,
            "unexpected HTTP status",
        ));
    }
    Ok(DownloadResp {
        data: api_resp.raw_body.clone(),
        api_resp,
        file_name,
    })
}
