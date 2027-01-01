use serde::Serialize;

use crate::error::LarkError;
use crate::service::common::PageQuery;

/// One page of online app logs.
pub type SparkLogSearchQuery<'a> = SparkRuntimeQuery<'a, SparkLogFilter<'a>>;
/// One page of online app traces.
pub type SparkTraceSearchQuery<'a> = SparkRuntimeQuery<'a, SparkTraceFilter<'a>>;

/// Shared time and paging options for [log](SparkLogSearchQuery) and
/// [trace](SparkTraceSearchQuery) searches. Times are Unix nanoseconds.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SparkRuntimeQuery<'a, F> {
    pub app_id: &'a str,
    pub page: PageQuery<'a>,
    pub start_timestamp_ns: Option<i64>,
    pub end_timestamp_ns: Option<i64>,
    filter: F,
}

impl<'a, F: Default> SparkRuntimeQuery<'a, F> {
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            page: PageQuery::new(),
            start_timestamp_ns: None,
            end_timestamp_ns: None,
            filter: F::default(),
        }
    }
}

impl<'a, F> SparkRuntimeQuery<'a, F> {
    pub fn start_timestamp_ns(mut self, value: i64) -> Self {
        self.start_timestamp_ns = Some(value);
        self
    }

    pub fn end_timestamp_ns(mut self, value: i64) -> Self {
        self.end_timestamp_ns = Some(value);
        self
    }

    /// Set the JSON body limit (1–100, default 50).
    pub fn page_size(mut self, size: i32) -> Self {
        self.page = self.page.page_size(size);
        self
    }

    /// Continue the same search with the previous page's opaque cursor.
    pub fn page_token(mut self, token: impl Into<Option<&'a str>>) -> Self {
        self.page = self.page.page_token(token);
        self
    }
}

#[derive(Serialize)]
pub(super) struct SearchBody<'a, F> {
    app_env: &'static str,
    limit: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_token: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_timestamp_ns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_timestamp_ns: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<&'a F>,
}

impl<F: Default + PartialEq> SparkRuntimeQuery<'_, F> {
    pub(super) fn body(&self) -> Result<SearchBody<'_, F>, LarkError> {
        let limit = self.page.page_size.unwrap_or(50);
        if !(1..=100).contains(&limit) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 100",
            ));
        }
        if let (Some(start), Some(end)) = (self.start_timestamp_ns, self.end_timestamp_ns)
            && start > end
        {
            return Err(LarkError::conflict(
                "start_timestamp_ns",
                "start_timestamp_ns exceeds end_timestamp_ns",
            ));
        }
        Ok(SearchBody {
            app_env: "runtime",
            limit,
            page_token: self.page.page_token.filter(|s| !s.is_empty()),
            start_timestamp_ns: self.start_timestamp_ns.map(|n| n.to_string()),
            end_timestamp_ns: self.end_timestamp_ns.map(|n| n.to_string()),
            filter: (self.filter != F::default()).then_some(&self.filter),
        })
    }
}

/// Log levels supported by the online log search.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SparkLogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

/// Set log filters through [`SparkLogSearchQuery`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct SparkLogFilter<'a> {
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    levels: &'a [SparkLogLevel],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    trace_ids: &'a [&'a str],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    log_ids: &'a [&'a str],
    #[serde(skip_serializing_if = "str::is_empty")]
    keyword: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    modules: &'a [&'a str],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    user_ids: &'a [&'a str],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pages: &'a [&'a str],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    apis: &'a [&'a str],
    #[serde(skip_serializing_if = "Option::is_none")]
    min_duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_duration_ms: Option<u64>,
}

impl<'a> SparkLogSearchQuery<'a> {
    pub fn levels(mut self, levels: &'a [SparkLogLevel]) -> Self {
        self.filter.levels = levels;
        self
    }

    pub fn trace_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.trace_ids = ids;
        self
    }

    /// To look up one log by ID, also set `page_size(1)`.
    pub fn log_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.log_ids = ids;
        self
    }

    pub fn keyword(mut self, keyword: &'a str) -> Self {
        self.filter.keyword = keyword.trim();
        self
    }

    pub fn modules(mut self, modules: &'a [&'a str]) -> Self {
        self.filter.modules = modules;
        self
    }

    pub fn user_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.user_ids = ids;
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

    pub fn min_duration_ms(mut self, ms: u64) -> Self {
        self.filter.min_duration_ms = Some(ms);
        self
    }

    pub fn max_duration_ms(mut self, ms: u64) -> Self {
        self.filter.max_duration_ms = Some(ms);
        self
    }

    pub(super) fn validate_duration(&self) -> Result<(), LarkError> {
        if let (Some(min), Some(max)) = (self.filter.min_duration_ms, self.filter.max_duration_ms)
            && min > max
        {
            return Err(LarkError::conflict(
                "min_duration_ms",
                "min_duration_ms exceeds max_duration_ms",
            ));
        }
        Ok(())
    }
}

/// Set trace filters through [`SparkTraceSearchQuery`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct SparkTraceFilter<'a> {
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    trace_ids: &'a [&'a str],
    #[serde(skip_serializing_if = "str::is_empty")]
    keyword: &'a str,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    user_ids: &'a [&'a str],
}

impl<'a> SparkTraceSearchQuery<'a> {
    pub fn trace_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.trace_ids = ids;
        self
    }

    /// Search for a keyword in the root span.
    pub fn root_span(mut self, keyword: &'a str) -> Self {
        self.filter.keyword = keyword.trim();
        self
    }

    pub fn user_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.user_ids = ids;
        self
    }
}
