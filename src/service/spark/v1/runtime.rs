//! Read online Spark application logs, traces, metrics and product analytics.

mod analytics;
mod metrics;
mod query;
mod series;
mod stack;

pub use analytics::{
    SparkAnalyticsData, SparkAnalyticsDevice, SparkAnalyticsGranularity, SparkAnalyticsMetric,
    SparkAnalyticsPoint, SparkAnalyticsQuery, SparkAnalyticsResp, SparkAnalyticsSeries,
};
pub use metrics::*;
pub use query::*;
pub use stack::*;

use serde::{Deserialize, Deserializer, Serialize};

use super::AppResource;
use super::sensitive_response::required_segment;
use crate::constants::AccessTokenType;
use crate::req::RequestOption;
use crate::resp::{ApiResp, CodeError};
use crate::service::common::{RestRequest, validate_user_json};
use crate::transport::SensitiveResource;
use crate::{JsonValue, LarkError};

// Spark sends nanoseconds as either decimal strings or integers. Never route
// them through floating point, even for a single timestamp.
fn timestamp<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Timestamp {
        Text(String),
        Integer(i64),
    }
    Ok(
        Option::<Timestamp>::deserialize(d)?.map(|value| match value {
            Timestamp::Text(text) => text,
            Timestamp::Integer(ns) => ns.to_string(),
        }),
    )
}

fn duration_ms<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum DurationMs {
        Number(f64),
        Text(String),
    }
    match Option::<DurationMs>::deserialize(d)? {
        Some(DurationMs::Number(ms)) => Ok(Some(ms)),
        Some(DurationMs::Text(ms)) => ms.parse().map(Some).map_err(serde::de::Error::custom),
        None => Ok(None),
    }
}

/// A log record. The server may provide module, user and duration metadata
/// inside `attributes` instead of at the top level.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkLogEntry {
    #[serde(alias = "id", alias = "logID", alias = "logId")]
    pub log_id: Option<String>,
    #[serde(alias = "traceID", alias = "traceId")]
    pub trace_id: Option<String>,
    #[serde(default, alias = "timestampNs", deserialize_with = "timestamp")]
    pub timestamp_ns: Option<String>,
    pub level: Option<String>,
    #[serde(alias = "severityText")]
    pub severity_text: Option<String>,
    pub module: Option<String>,
    #[serde(alias = "userID", alias = "userId")]
    pub user_id: Option<String>,
    #[serde(default, alias = "durationMs", deserialize_with = "duration_ms")]
    pub duration_ms: Option<f64>,
    pub message: Option<String>,
    pub body: Option<JsonValue>,
    /// Original object or ordered list of key/value pairs, including nested values.
    pub attributes: Option<JsonValue>,
}

impl SparkLogEntry {
    pub fn level(&self) -> Option<&str> {
        self.level
            .as_deref()
            .filter(|s| !s.is_empty())
            .or(self.severity_text.as_deref())
    }
}

/// A trace summary or an individual span. The server can return several rows
/// for one trace. The SDK preserves their order and parent relationships.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkTraceItem {
    #[serde(alias = "traceID", alias = "traceId")]
    pub trace_id: Option<String>,
    #[serde(alias = "spanID", alias = "spanId")]
    pub span_id: Option<String>,
    #[serde(alias = "parentSpanID", alias = "parentSpanId")]
    pub parent_span_id: Option<String>,
    #[serde(alias = "span_name", alias = "spanName")]
    pub name: Option<String>,
    #[serde(alias = "rootSpan")]
    pub root_span: Option<String>,
    #[serde(alias = "spanCount")]
    pub span_count: Option<u64>,
    #[serde(alias = "userID", alias = "userId")]
    pub user_id: Option<String>,
    #[serde(
        default,
        alias = "startTimeNs",
        alias = "start_time_unix_nano",
        alias = "startTimeUnixNano",
        deserialize_with = "timestamp"
    )]
    pub start_time_ns: Option<String>,
    #[serde(
        default,
        alias = "endTimeNs",
        alias = "end_time_unix_nano",
        alias = "endTimeUnixNano",
        deserialize_with = "timestamp"
    )]
    pub end_time_ns: Option<String>,
    #[serde(default, alias = "durationMs", deserialize_with = "duration_ms")]
    pub duration_ms: Option<f64>,
    pub status: Option<String>,
    pub module: Option<String>,
    #[serde(alias = "isBreak")]
    pub is_break: Option<bool>,
    pub attributes: Option<JsonValue>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkTrace {
    #[serde(alias = "traceID", alias = "traceId")]
    pub trace_id: Option<String>,
    #[serde(alias = "isBreak")]
    pub is_break: Option<bool>,
    pub attributes: Option<JsonValue>,
    #[serde(default, alias = "span_items", alias = "spanItems")]
    pub spans: Vec<SparkTraceItem>,
}

/// One response page. Continue with the original query and [`Self::next_page_token`].
#[derive(Debug, Clone, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
#[non_exhaustive]
pub struct SparkRuntimePage<T> {
    #[serde(
        default,
        alias = "log_items",
        alias = "logItems",
        alias = "trace_items",
        alias = "traceItems",
        alias = "spans",
        alias = "span_items",
        alias = "spanItems"
    )]
    pub items: Vec<T>,
    #[serde(alias = "hasMore")]
    pub has_more: Option<bool>,
    #[serde(
        alias = "pageToken",
        alias = "next_page_token",
        alias = "nextPageToken"
    )]
    pub page_token: Option<String>,
}

impl<T> SparkRuntimePage<T> {
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

pub type SparkLogPage = SparkRuntimePage<SparkLogEntry>;
pub type SparkTracePage = SparkRuntimePage<SparkTraceItem>;

impl_resp!(SparkLogSearchResp, SparkLogPage);
impl_resp!(SparkTraceSearchResp, SparkTracePage);
impl_resp!(SparkTraceResp, SparkTrace);

#[derive(Deserialize)]
#[serde(untagged)]
enum LogData {
    Items(Vec<SparkLogEntry>),
    Page(SparkLogPage),
}

// Exact-ID searches may return a bare array or put the array in data and
// pagination fields on the envelope. Check the status and code before use.
fn decode_logs(response: &ApiResp) -> Result<(CodeError, Option<SparkLogPage>), LarkError> {
    if response.raw_body.trim_ascii_start().starts_with(b"[") {
        response.check_status()?;
        let items = response.decode_private()?;
        return Ok((
            CodeError::default(),
            Some(SparkLogPage {
                items,
                has_more: None,
                page_token: None,
            }),
        ));
    }
    let raw = response.decode_json_for::<LogData>(Some(SensitiveResource::SparkLogs))?;
    let page = match raw.data {
        None => None,
        Some(LogData::Page(page)) => Some(page),
        Some(LogData::Items(items)) => {
            let mut page: SparkLogPage = response.decode_private()?;
            page.items = items;
            Some(page)
        }
    };
    Ok((raw.code_error, page))
}

#[derive(Serialize)]
struct TraceBody<'a> {
    app_env: &'static str,
    trace_id: &'a str,
}

#[derive(Deserialize)]
struct TraceData {
    #[serde(alias = "trace_detail", alias = "traceDetail")]
    trace: Option<SparkTrace>,
    #[serde(flatten)]
    direct: SparkTrace,
}

impl AppResource<'_> {
    /// Search online logs with a user access token and `spark:app:read`.
    /// Returns one page without resolving stack traces or fetching other records.
    pub async fn search_logs(
        &self,
        query: &SparkLogSearchQuery<'_>,
        option: &RequestOption,
    ) -> Result<SparkLogSearchResp, LarkError> {
        validate_user_json(self.config, option)?;
        let app_id = required_segment("app_id", query.app_id)?;
        query.validate_duration()?;
        let api_resp = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/search_logs",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&query.body()?)?
        .send_raw()
        .await?;
        let (code_error, data) = decode_logs(&api_resp)
            .map_err(|error| SensitiveResource::SparkLogs.redact_error(&api_resp, error))?;
        Ok(SparkLogSearchResp {
            api_resp,
            code_error,
            data,
        })
    }

    /// Search online traces with a user access token and `spark:app:read`.
    pub async fn search_traces(
        &self,
        query: &SparkTraceSearchQuery<'_>,
        option: &RequestOption,
    ) -> Result<SparkTraceSearchResp, LarkError> {
        validate_user_json(self.config, option)?;
        let app_id = required_segment("app_id", query.app_id)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/search_traces",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&query.body()?)?
        .send_response::<SparkTracePage, SparkTraceSearchResp>()
        .await
    }

    /// Fetch a single online trace and its spans with a user token and `spark:app:read`.
    pub async fn get_trace(
        &self,
        app_id: &str,
        trace_id: &str,
        option: &RequestOption,
    ) -> Result<SparkTraceResp, LarkError> {
        validate_user_json(self.config, option)?;
        let app_id = required_segment("app_id", app_id)?;
        let trace_id = trace_id.trim();
        if trace_id.is_empty() {
            return Err(LarkError::missing("trace_id", "trace_id must not be empty"));
        }
        let (api_resp, raw) = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/trace",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&TraceBody {
            app_env: "runtime",
            trace_id,
        })?
        .send::<TraceData>()
        .await?;
        let data = raw.data.map(|wire| {
            let mut trace = wire.trace.unwrap_or(wire.direct);
            if trace.trace_id.as_deref().is_none_or(str::is_empty) {
                trace.trace_id = trace.spans.first().and_then(|span| span.trace_id.clone());
            }
            trace
        });
        Ok(SparkTraceResp {
            api_resp,
            code_error: raw.code_error,
            data,
        })
    }
}
