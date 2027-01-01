//! Online Spark user and page-view statistics.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::super::require_app_reader;
use super::series::{SeriesData, integer_timestamp};
use super::{AppResource, required_segment};
use crate::constants::AccessTokenType;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_json_options};
use crate::{JsonValue, LarkError};

/// A product metric for the online app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum SparkAnalyticsMetric {
    /// Active users.
    ActiveUser,
    /// New users.
    NewUser,
    /// Total users.
    TotalUser,
    /// Page views across the selected pages and devices.
    PageView,
}

/// Time unit for the server's aggregation of product metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[non_exhaustive]
pub enum SparkAnalyticsGranularity {
    /// Daily totals (default).
    Day,
    /// Weekly totals.
    Week,
    /// Monthly totals.
    Month,
}

/// Device category used to filter product metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum SparkAnalyticsDevice {
    /// Desktop clients.
    Desktop,
    /// Mobile clients.
    Mobile,
}

/// A user or page-view query over an explicit range of Unix nanoseconds.
#[must_use]
#[derive(Debug, Clone, Copy)]
pub struct SparkAnalyticsQuery<'a> {
    app_id: &'a str,
    metrics: &'a [SparkAnalyticsMetric],
    start_ns: i64,
    end_ns: i64,
    granularity: SparkAnalyticsGranularity,
    filter: AnalyticsFilter<'a>,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
struct AnalyticsFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    page: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    device_types: Option<[SparkAnalyticsDevice; 1]>,
}

impl<'a> SparkAnalyticsQuery<'a> {
    /// Select at least one metric. The default is daily aggregation across
    /// all pages and devices. Supply both timestamps in Unix nanoseconds.
    pub fn new(
        app_id: &'a str,
        metrics: &'a [SparkAnalyticsMetric],
        start_ns: i64,
        end_ns: i64,
    ) -> Self {
        Self {
            app_id,
            metrics,
            start_ns,
            end_ns,
            granularity: SparkAnalyticsGranularity::Day,
            filter: AnalyticsFilter::default(),
        }
    }

    /// Set the aggregation unit.
    pub fn granularity(mut self, unit: SparkAnalyticsGranularity) -> Self {
        self.granularity = unit;
        self
    }

    /// Filter by one frontend page or route. Blank input clears this filter.
    pub fn page(mut self, page: &'a str) -> Self {
        let page = page.trim();
        self.filter.page = (!page.is_empty()).then_some(page);
        self
    }

    /// Restrict results to one device category.
    pub fn device_type(mut self, device: SparkAnalyticsDevice) -> Self {
        self.filter.device_types = Some([device]);
        self
    }
}

#[derive(Serialize)]
struct AnalyticsBody<'a> {
    metric_types: &'a [SparkAnalyticsMetric],
    start_timestamp_ns: String,
    end_timestamp_ns: String,
    time_aggregation_unit: SparkAnalyticsGranularity,
    need_pack_lack_point: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<AnalyticsFilter<'a>>,
}

/// An observation in a series or a flat row with multiple readings.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkAnalyticsPoint {
    /// Unix nanoseconds, decoded from an integer or decimal string.
    #[serde(
        alias = "timestampNs",
        alias = "time_ns",
        alias = "timeNs",
        alias = "time",
        alias = "ts",
        deserialize_with = "integer_timestamp"
    )]
    pub timestamp_ns: i64,
    /// Original metric identifier if present on the point.
    #[serde(
        alias = "metricType",
        alias = "metric_name",
        alias = "metricName",
        alias = "name"
    )]
    pub metric_type: Option<String>,
    /// Original dimension map or ordered key/value pairs.
    #[serde(alias = "dimension", alias = "labels", alias = "tags")]
    pub dimensions: Option<JsonValue>,
    /// Single reading. Missing and null readings remain absent.
    pub value: Option<JsonValue>,
    /// Named or positional readings, including any explicit nulls.
    #[serde(alias = "value_map", alias = "valueMap")]
    pub values: Option<JsonValue>,
    /// Inline readings and additional fields returned by Spark.
    #[serde(flatten)]
    pub extra: BTreeMap<String, JsonValue>,
}

/// A named product metric with its original observations.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkAnalyticsSeries {
    /// Server metric identifier, including unknown values.
    #[serde(
        alias = "metricType",
        alias = "metric_name",
        alias = "metricName",
        alias = "name"
    )]
    pub metric_type: Option<String>,
    /// Optional display label supplied by Spark.
    #[serde(alias = "series")]
    pub label: Option<String>,
    /// Dimensions shared by the series.
    #[serde(alias = "dimension", alias = "labels", alias = "tags")]
    pub dimensions: Option<JsonValue>,
    /// Observations in server order.
    #[serde(alias = "data_points", alias = "dataPoints", alias = "items")]
    pub points: Vec<SparkAnalyticsPoint>,
}

/// Product analytics with gaps and distinct dimensions preserved.
#[derive(Debug, Clone, Deserialize)]
#[serde(from = "SeriesData<SparkAnalyticsSeries, SparkAnalyticsPoint>")]
#[non_exhaustive]
pub struct SparkAnalyticsData {
    /// Nested series in server order. Match by metric type when available.
    pub series: Vec<SparkAnalyticsSeries>,
    /// Flat observations returned outside the nested series.
    pub points: Vec<SparkAnalyticsPoint>,
}

impl From<SeriesData<SparkAnalyticsSeries, SparkAnalyticsPoint>> for SparkAnalyticsData {
    fn from(data: SeriesData<SparkAnalyticsSeries, SparkAnalyticsPoint>) -> Self {
        let (series, points) = data.into_parts();
        Self { series, points }
    }
}

impl_resp!(SparkAnalyticsResp, SparkAnalyticsData);

impl AppResource<'_> {
    /// Query online user or page-view analytics with an explicit user or tenant token and
    /// `spark:app:read`. This read uses the client's standard retry policy.
    /// Timestamps are Unix nanoseconds. Results retain gaps and server order.
    pub async fn query_analytics(
        &self,
        query: &SparkAnalyticsQuery<'_>,
        option: &RequestOption,
    ) -> Result<SparkAnalyticsResp, LarkError> {
        require_app_reader(option)?;
        validate_json_options(self.config, option)?;
        let app_id = required_segment("app_id", query.app_id)?;
        if query.metrics.is_empty() {
            return Err(LarkError::missing(
                "metrics",
                "at least one analytics metric is required",
            ));
        }
        if query.start_ns > query.end_ns {
            return Err(LarkError::conflict(
                "start_timestamp_ns",
                "start_timestamp_ns exceeds end_timestamp_ns",
            ));
        }
        let filter = query.filter;
        let body = AnalyticsBody {
            metric_types: query.metrics,
            start_timestamp_ns: query.start_ns.to_string(),
            end_timestamp_ns: query.end_ns.to_string(),
            time_aggregation_unit: query.granularity,
            need_pack_lack_point: false,
            filter: (filter.page.is_some() || filter.device_types.is_some()).then_some(filter),
        };
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/query_analytics_data",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .send_response::<SparkAnalyticsData, SparkAnalyticsResp>()
        .await
    }
}
