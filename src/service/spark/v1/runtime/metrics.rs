use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use super::{AppResource, required_segment};
use crate::constants::AccessTokenType;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};
use crate::{JsonValue, LarkError};

/// Runtime series supported by Spark's online metrics endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum SparkMetric {
    #[serde(rename = "client_api_request_count")]
    RequestCount,
    #[serde(rename = "client_api_request_error_count")]
    RequestErrorCount,
    #[serde(rename = "client_api_request_latency_p50")]
    LatencyP50,
    #[serde(rename = "client_api_request_latency_p99")]
    LatencyP99,
    #[serde(rename = "cpu_usage")]
    CpuUsage,
    #[serde(rename = "mem_usage")]
    MemoryUsage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SparkMetricInterval {
    #[serde(rename = "1m")]
    Minute,
    #[serde(rename = "1h")]
    Hour,
    #[serde(rename = "1d")]
    Day,
}

/// A metrics query over an explicit range of Unix seconds.
#[derive(Debug, Clone, Copy)]
pub struct SparkMetricsQuery<'a> {
    app_id: &'a str,
    metric_names: &'a [SparkMetric],
    start: i64,
    end: i64,
    interval: SparkMetricInterval,
    filter: MetricFilter<'a>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
struct MetricFilter<'a> {
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pages: &'a [&'a str],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    apis: &'a [&'a str],
}

impl<'a> SparkMetricsQuery<'a> {
    /// Sample by minute through six hours, by hour through seven days,
    /// and by day for longer ranges.
    pub fn new(
        app_id: &'a str,
        metric_names: &'a [SparkMetric],
        start_seconds: i64,
        end_seconds: i64,
    ) -> Self {
        let interval = match end_seconds.abs_diff(start_seconds) {
            0..=21_600 => SparkMetricInterval::Minute,
            21_601..=604_800 => SparkMetricInterval::Hour,
            _ => SparkMetricInterval::Day,
        };
        Self {
            app_id,
            metric_names,
            start: start_seconds,
            end: end_seconds,
            interval,
            filter: MetricFilter::default(),
        }
    }

    /// Override the interval selected from the duration.
    pub fn down_sample(mut self, interval: SparkMetricInterval) -> Self {
        self.interval = interval;
        self
    }

    pub fn pages(mut self, pages: &'a [&'a str]) -> Self {
        self.filter.pages = pages;
        self
    }

    pub fn apis(mut self, apis: &'a [&'a str]) -> Self {
        self.filter.apis = apis;
        self
    }
}

#[derive(Serialize)]
struct MetricsBody<'a> {
    metric_names: &'a [SparkMetric],
    start_timestamp: String,
    end_timestamp: String,
    down_sample: SparkMetricInterval,
    need_pack_lack_point: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<MetricFilter<'a>>,
}

fn seconds<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Seconds {
        Number(i64),
        Text(String),
    }
    match Seconds::deserialize(d)? {
        Seconds::Number(n) => Ok(n),
        Seconds::Text(s) => s.parse().map_err(serde::de::Error::custom),
    }
}

/// A single observation. Flat points can carry multiple values at one timestamp.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkMetricPoint {
    #[serde(
        alias = "timestampSec",
        alias = "time",
        alias = "ts",
        deserialize_with = "seconds"
    )]
    pub timestamp: i64,
    #[serde(alias = "metricName", alias = "name")]
    pub metric_name: Option<String>,
    #[serde(alias = "dimension", alias = "labels", alias = "tags")]
    pub dimensions: Option<JsonValue>,
    pub value: Option<JsonValue>,
    /// The server may return a map, named readings or an ordered list of values.
    #[serde(alias = "value_map", alias = "valueMap")]
    pub values: Option<JsonValue>,
    /// Inline readings such as `total` and `error`, and other server fields.
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

/// A series with its own ordered observations and optional dimensions.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkMetricSeries {
    #[serde(
        alias = "metricName",
        alias = "name",
        alias = "metric_type",
        alias = "metricType"
    )]
    pub metric_name: Option<String>,
    #[serde(alias = "series")]
    pub label: Option<String>,
    #[serde(alias = "dimension", alias = "labels", alias = "tags")]
    pub dimensions: Option<JsonValue>,
    #[serde(alias = "data_points", alias = "dataPoints", alias = "items")]
    pub points: Vec<SparkMetricPoint>,
}

/// Spark can return nested series or flat points. Preserve both forms without
/// merging distinct dimensions or filling missing observations with zeroes.
#[derive(Debug, Clone, Deserialize)]
#[serde(from = "MetricsData")]
#[non_exhaustive]
pub struct SparkMetricsData {
    pub series: Vec<SparkMetricSeries>,
    pub points: Vec<SparkMetricPoint>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum MetricRow {
    Series(SparkMetricSeries),
    Point(SparkMetricPoint),
}

#[derive(Deserialize)]
struct MetricsData {
    #[serde(default)]
    series: Vec<MetricRow>,
    #[serde(default)]
    items: Vec<MetricRow>,
    #[serde(default, alias = "data_points", alias = "dataPoints")]
    points: Vec<SparkMetricPoint>,
}

impl From<MetricsData> for SparkMetricsData {
    fn from(data: MetricsData) -> Self {
        let mut series = Vec::new();
        let mut points = data.points;
        for row in data.series.into_iter().chain(data.items) {
            match row {
                MetricRow::Series(s) => series.push(s),
                MetricRow::Point(p) => points.push(p),
            }
        }
        Self { series, points }
    }
}

impl_resp!(SparkMetricsResp, SparkMetricsData);

impl AppResource<'_> {
    /// Query online runtime metrics with a user access token and `spark:app:read`.
    pub async fn query_metrics(
        &self,
        query: &SparkMetricsQuery<'_>,
        option: &RequestOption,
    ) -> Result<SparkMetricsResp, LarkError> {
        validate_user_json(self.config, option)?;
        let app_id = required_segment("app_id", query.app_id)?;
        if query.metric_names.is_empty() {
            return Err(LarkError::IllegalParam(
                "at least one metric is required".into(),
            ));
        }
        if query.start > query.end {
            return Err(LarkError::IllegalParam(
                "start_timestamp exceeds end_timestamp".into(),
            ));
        }
        let filter = query.filter;
        let body = MetricsBody {
            metric_names: query.metric_names,
            start_timestamp: query.start.to_string(),
            end_timestamp: query.end.to_string(),
            down_sample: query.interval,
            need_pack_lack_point: false,
            filter: (!filter.pages.is_empty() || !filter.apis.is_empty()).then_some(filter),
        };
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/query_metrics_data",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .send_response::<SparkMetricsData, SparkMetricsResp>()
        .await
    }
}
