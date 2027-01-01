use serde::{Deserialize, Deserializer};

use super::sensitive_response::required_segment;
use super::{AppResource, require_app_user};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest};

/// Query one page of DDL changes in a Spark app's database.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SparkDdlChangeQuery<'a> {
    pub app_id: &'a str,
    pub env: Option<&'a str>,
    pub table: Option<&'a str>,
    pub change_id: Option<&'a str>,
    pub since: Option<&'a str>,
    pub until: Option<&'a str>,
    pub page: PageQuery<'a>,
}

impl<'a> SparkDdlChangeQuery<'a> {
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            env: None,
            table: None,
            change_id: None,
            since: None,
            until: None,
            page: PageQuery::new(),
        }
    }

    /// Select `dev` or `online`. Omit to let Spark select the environment.
    pub fn env(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.env = value.into();
        self
    }

    pub fn table(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.table = value.into();
        self
    }

    /// Look up one change by exact ID. A miss returns an empty page.
    pub fn change_id(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.change_id = value.into();
        self
    }

    /// Include changes at or after this RFC 3339 timestamp.
    pub fn since(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.since = value.into();
        self
    }

    /// Include changes at or before this RFC 3339 timestamp.
    pub fn until(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.until = value.into();
        self
    }

    /// Set the page size. The SDK sends 20 when unset, matching the official CLI.
    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page = self.page.page_size(value);
        self
    }

    /// Pass the previous response's cursor back unchanged.
    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page = self.page.page_token(value);
        self
    }
}

/// One page of DDL changes returned by Spark.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkDdlChangePage {
    #[serde(default)]
    pub items: Vec<SparkDdlChange>,
    pub has_more: Option<bool>,
    pub page_token: Option<String>,
}

impl SparkDdlChangePage {
    /// Return an opaque cursor only when Spark reports another page.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

/// A recorded change to a Spark app's database schema.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkDdlChange {
    pub change_id: Option<String>,
    pub changed_at: Option<String>,
    #[serde(default, deserialize_with = "deserialize_operator")]
    pub operator: Option<SparkDdlOperator>,
    pub target_table: Option<String>,
    pub change_type: Option<String>,
    pub summary: Option<String>,
    /// The original DDL statement supplied by Spark.
    pub statement: Option<String>,
}

/// A DDL operator returned as an encoded identity or plain text.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum SparkDdlOperator {
    Identity {
        id: Option<String>,
        name: Option<String>,
    },
    Text(String),
}

fn deserialize_operator<'de, D>(deserializer: D) -> Result<Option<SparkDdlOperator>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Option::<String>::deserialize(deserializer)?;
    Ok(raw.filter(|value| !value.trim().is_empty()).map(|value| {
        if let Ok(identity @ SparkDdlOperator::Identity { .. }) = serde_json::from_str(&value) {
            return identity;
        }
        SparkDdlOperator::Text(value)
    }))
}

impl_resp!(SparkDdlChangeResp, SparkDdlChangePage);

impl AppResource<'_> {
    /// List DDL changes with a user access token and the `spark:app:read` scope.
    pub async fn list_ddl_changes(
        &self,
        query: &SparkDdlChangeQuery<'_>,
        option: &RequestOption,
    ) -> Result<SparkDdlChangeResp, LarkError> {
        require_app_user(option)?;
        let app_id = required_segment("app_id", query.app_id)?;
        let page_size = query.page.page_size.unwrap_or(20);
        if page_size <= 0 {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be positive",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/db/changelog_list",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .query("env", query.env)
        .query("table", query.table)
        .query("change_id", query.change_id)
        .query("since", query.since)
        .query("until", query.until)
        .page_query(query.page.page_size(page_size))
        .send_response::<SparkDdlChangePage, SparkDdlChangeResp>()
        .await
    }
}
