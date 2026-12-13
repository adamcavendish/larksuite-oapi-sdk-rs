use serde::Deserialize;

use super::{AppTableResource, require_app_user};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest};

/// Query one page of tables in a Spark app's database.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SparkTableListQuery<'a> {
    pub app_id: &'a str,
    pub page: PageQuery<'a>,
    pub env: Option<&'a str>,
}

impl<'a> SparkTableListQuery<'a> {
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            page: PageQuery::new(),
            env: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page = self.page.page_size(value);
        self
    }

    /// Pass the previous response's cursor back unchanged.
    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page = self.page.page_token(value);
        self
    }

    /// Select `dev` or `online`. Omit to let Spark select the environment.
    pub fn env(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.env = value.into();
        self
    }
}

/// Select a table and optionally request its CREATE TABLE statement.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SparkTableSchemaQuery<'a> {
    pub app_id: &'a str,
    pub table_name: &'a str,
    pub env: Option<&'a str>,
    pub ddl: bool,
}

impl<'a> SparkTableSchemaQuery<'a> {
    pub fn new(app_id: &'a str, table_name: &'a str) -> Self {
        Self {
            app_id,
            table_name,
            env: None,
            ddl: false,
        }
    }

    /// Select `dev` or `online`. Omit to let Spark select the environment.
    pub fn env(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.env = value.into();
        self
    }

    /// Request the server's DDL format.
    pub fn ddl(mut self) -> Self {
        self.ddl = true;
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkTablePage {
    pub items: Option<Vec<SparkTableMetadata>>,
    pub has_more: Option<bool>,
    pub page_token: Option<String>,
}

impl SparkTablePage {
    /// Return the cursor only when Spark reports another page.
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

/// Structured metadata returned by Spark for a database table.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkTableMetadata {
    pub name: Option<String>,
    pub description: Option<String>,
    pub columns: Option<Vec<SparkTableColumn>>,
    pub indexes: Option<Vec<SparkTableIndex>>,
    pub constraints: Option<Vec<SparkTableConstraint>>,
    pub estimated_row_count: Option<i64>,
    pub size_bytes: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkTableColumn {
    pub name: Option<String>,
    pub description: Option<String>,
    pub data_type: Option<String>,
    pub is_primary_key: Option<bool>,
    pub is_unique: Option<bool>,
    pub is_auto_increment: Option<bool>,
    pub is_array: Option<bool>,
    pub is_allow_null: Option<bool>,
    pub default_value: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkTableIndex {
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub index_type: Option<String>,
    /// Column names in index order.
    pub columns: Option<Vec<String>>,
    pub definition: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkTableConstraint {
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub constraint_type: Option<String>,
    pub columns: Option<Vec<String>>,
    pub referenced_table: Option<String>,
    pub referenced_columns: Option<Vec<String>>,
}

/// One table's schema. A DDL response may omit all structured fields.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SparkTableSchema {
    #[serde(flatten)]
    pub table: SparkTableMetadata,
    pub ddl: Option<String>,
}

impl_resp!(SparkTableListResp, SparkTablePage);
impl_resp!(SparkTableSchemaResp, SparkTableSchema);

impl AppTableResource<'_> {
    /// List one page of tables with a user token and the `spark:app:read` scope.
    pub async fn list_tables(
        &self,
        query: &SparkTableListQuery<'_>,
        option: &RequestOption,
    ) -> Result<SparkTableListResp, LarkError> {
        require_app_user(option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/tables",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", query.app_id)
        .query("env", query.env)
        .page_query(query.page)
        .send_response::<SparkTablePage, SparkTableListResp>()
        .await
    }

    /// Read a table's schema with a user token and the `spark:app:read` scope.
    pub async fn get_table_schema(
        &self,
        query: &SparkTableSchemaQuery<'_>,
        option: &RequestOption,
    ) -> Result<SparkTableSchemaResp, LarkError> {
        require_app_user(option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/tables/:table_name",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", query.app_id)
        .path_param("table_name", query.table_name)
        .query("env", query.env)
        .query("format", query.ddl.then_some("ddl"))
        .send_response::<SparkTableSchema, SparkTableSchemaResp>()
        .await
    }
}
