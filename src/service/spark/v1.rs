//! Spark application, cloud-session, storage, and database APIs.
//!
//! Cloud sessions use `session` with a user token. See `examples/spark_sessions.rs`
//! for queue-aware polling; a finished turn does not imply publication.

mod app_operations;
pub use app_operations::{
    App, AppEnum, ApplyConfig, BatchUpdateTableRecordsAppTableQuery,
    BatchUpdateTableRecordsAppTableReqBody, BatchUpdateTableRecordsAppTableRespData,
    CreateAppAccessScopeResult, CreateAppReqBody, CreateAppRespData,
    DeleteTableRecordsAppTableQuery, GetAppVisibilityAppRespData, GetEnumDetailAppEnumRespData,
    GetEnumListAppEnumQuery, GetEnumListAppEnumRespData, GetTableRecordListAppTableQuery,
    GetTableRecordListAppTableRespData, GetViewRecordListAppViewQuery,
    GetViewRecordListAppViewRespData, IconAppRespData, IdConvertDirectoryUserReqBody,
    IdConvertDirectoryUserRespData, IdMapItem, PatchAppReqBody, PatchAppRespData,
    PatchTableRecordsAppTableQuery, PatchTableRecordsAppTableReqBody,
    PatchTableRecordsAppTableRespData, PostTableRecordsAppTableQuery,
    PostTableRecordsAppTableReqBody, PostTableRecordsAppTableRespData, SparkUploadFile,
    TypedBatchUpdateTableRecordsAppTableResp, TypedCreateAppResp, TypedGetAppVisibilityAppResp,
    TypedGetEnumDetailAppEnumResp, TypedGetEnumListAppEnumResp,
    TypedGetTableRecordListAppTableResp, TypedGetViewRecordListAppViewResp, TypedIconAppResp,
    TypedIdConvertDirectoryUserResp, TypedPatchAppResp, TypedPatchTableRecordsAppTableResp,
    TypedPostTableRecordsAppTableResp, TypedUploadAppStorageResp,
    TypedUploadCompleteAppStorageResp, TypedUploadHtmlCodeAndReleaseAppResp,
    TypedUploadInitializeAppStorageResp, UpdateAppVisibilityAppReqBody, UploadAppStorageReqBody,
    UploadAppStorageRespData, UploadCompleteAppStorageReqBody, UploadCompleteAppStorageRespData,
    UploadHtmlCodeAndReleaseAppRespData, UploadInitializeAppStorageReqBody,
    UploadInitializeAppStorageRespData, UploadPartAppStorageReqBody,
};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::{FormDataField, ReqBody, RequestOption};
use crate::service::common::{
    DownloadResp, DownloadStreamResp, JsonResp, PageQuery, RestRequest, parse_v2,
    validate_authorization, validate_json_options, validate_path_id,
};
use crate::service::go_compatibility::{GoCompatibility, GoCompatibilityEndpoint};
use serde::Serialize;

mod automation;
mod cache;
mod collaborator;
mod db_audit;
mod db_recovery;
mod ddl_changes;
mod env_var;
mod features;
mod lark_integration;
mod management;
mod openapi_key;
mod page_source;
mod release;
mod role;
mod runtime;
mod sensitive_response;
mod session;
mod sql;
mod table;
mod table_transfer;
pub use automation::*;
pub use cache::{CacheResource, SparkCacheEntry, SparkCacheKey, SparkCacheRemoval};
pub use collaborator::*;
pub use db_audit::*;
pub use db_recovery::{
    DbDevEnvironment, DbRecoveryChange, DbRecoveryPreview, DbRecoveryPreviewStatus,
    DbRecoveryRequest, DbRecoveryStatus,
};
pub use ddl_changes::*;
pub use env_var::{
    DeleteEnvVarsResult, EnvVarResource, ListEnvVarsQuery, SetEnvVarResult, SparkEnvVar,
    SparkEnvVarPage, SparkEnvironment,
};
pub use lark_integration::*;
pub use management::{
    AppAvailableScopeResource, AvailableScopeData, AvailableScopeMode, AvailableScopeResp,
    AvailableScopeUpdate, ReleaseAction, ReleaseNodeResult, ReleaseNodeUpdate,
    SparkAnalyticsOverview, SparkAnalyticsOverviewResp, SparkCreditUsage, SparkCreditUsagePoint,
    SparkCreditUsageResp, SparkOverviewMetric, SparkUsageRange, UpdateAppReleaseData,
    UpdateAppReleaseResp, UpdateAvailableScopeResp,
};
pub use openapi_key::*;
pub use page_source::*;
pub use release::*;
pub use role::*;
pub use runtime::*;
pub use session::*;
pub use sql::*;
pub use table::*;
pub use table_transfer::{
    SparkTableExportFormat, SparkTableExportQuery, SparkTableImportRequest, SparkTableImportResp,
    SparkTableImportResult,
};

pub type CreateAppResp = JsonResp;
pub type DeleteAppResp = JsonResp;
pub type GetAppVisibilityAppResp = JsonResp;
pub type IconAppResp = JsonResp;
pub type ListAppResp = JsonResp;
pub type PatchAppResp = JsonResp;
pub type SqlCommandsAppResp = JsonResp;
pub type GetDbQuotaResp = JsonResp;
pub type PreviewDbMigrationResp = JsonResp;
pub type ApplyDbMigrationResp = JsonResp;
pub type GetDbMigrationStatusResp = JsonResp;
pub type UpdateAppVisibilityAppResp = JsonResp;
pub type UploadHtmlCodeAndReleaseAppResp = JsonResp;
pub type GetEnumDetailAppEnumResp = JsonResp;
pub type GetEnumListAppEnumResp = JsonResp;
pub type UploadAppStorageResp = JsonResp;
pub type UploadCompleteAppStorageResp = JsonResp;
pub type UploadInitializeAppStorageResp = JsonResp;
pub type UploadPartAppStorageResp = JsonResp;
pub type ListFilesAppStorageResp = JsonResp;
pub type GetFileAppStorageResp = JsonResp;
pub type SignFileAppStorageResp = JsonResp;
pub type GetFileQuotaAppStorageResp = JsonResp;
pub type PreUploadFileAppStorageResp = JsonResp;
pub type UploadFileCallbackAppStorageResp = JsonResp;
pub type BatchRemoveFilesAppStorageResp = JsonResp;
pub type BatchUpdateTableRecordsAppTableResp = JsonResp;
pub type DeleteTableRecordsAppTableResp = JsonResp;
pub type GetTableDetailAppTableResp = JsonResp;
pub type GetTableListAppTableResp = JsonResp;
pub type GetTableRecordListAppTableResp = JsonResp;
pub type PatchTableRecordsAppTableResp = JsonResp;
pub type PostTableRecordsAppTableResp = JsonResp;
pub type GetViewRecordListAppViewResp = JsonResp;
pub type IdConvertDirectoryUserResp = JsonResp;
pub type CreateDbSyncResp = JsonResp;
pub type ListDbSyncResp = JsonResp;
pub type GetDbSyncResp = JsonResp;
pub type UpdateDbSyncResp = JsonResp;
pub type EnableDbSyncResp = JsonResp;
pub type DisableDbSyncResp = JsonResp;
pub type DeleteDbSyncResp = JsonResp;
pub type CreateAppReleaseResp = JsonResp;
pub type ListAppReleaseResp = JsonResp;

const EMPTY_PARAMS: [(&str, &str); 0] = [];

// Existing Spark reads must not silently switch to a managed tenant identity.
fn require_app_reader(option: &RequestOption) -> Result<(), LarkError> {
    if crate::transport::explicit_user_or_tenant_token(option).is_none_or(|t| t.trim().is_empty()) {
        return Err(LarkError::IllegalParam(
            "an explicit user or tenant access token is required".into(),
        ));
    }
    Ok(())
}

pub(super) fn require_app_user(option: &RequestOption) -> Result<(), LarkError> {
    if option
        .user_access_token
        .as_deref()
        .is_none_or(|token| token.trim().is_empty())
    {
        return Err(LarkError::IllegalParam(
            "Spark apps require a user access token".into(),
        ));
    }
    Ok(())
}

/// Query parameters for Spark database usage and quota.
///
/// Leave `env` unset to let the platform select the app's environment.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct GetDbQuotaQuery<'a> {
    pub app_id: &'a str,
    pub env: Option<&'a str>,
}

impl<'a> GetDbQuotaQuery<'a> {
    pub fn new(app_id: &'a str) -> Self {
        Self { app_id, env: None }
    }

    pub fn env(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.env = value.into();
        self
    }
}

/// Exactly one app locator for source export. Empty locators are rejected locally.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportAppLocator<'a> {
    AppId(&'a str),
    MetaToken(&'a str),
}

/// Export failures retain HTTP metadata and a bounded response-body prefix.
#[derive(Debug, thiserror::Error)]
pub enum ExportAppError {
    #[error(transparent)]
    Request(#[from] LarkError),
    #[error("Spark app export returned a non-archive response (HTTP {status})", status = .api_resp.status_code)]
    InvalidResponse {
        /// At most 4 KiB of the response body is retained in `raw_body`.
        api_resp: Box<crate::resp::ApiResp>,
        /// Platform error, when the bounded body is a complete error envelope.
        code_error: Option<Box<crate::resp::CodeError>>,
    },
}

#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct SparkPageQuery<'a> {
    pub page: PageQuery<'a>,
}

impl<'a> SparkPageQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }
}

/// Server-side filters for apps visible to the caller.
///
/// All fields are optional. An explicit owner must be a nonempty `ou_` open ID;
/// surrounding whitespace is trimmed before validation and sending.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct ListAppQuery<'a> {
    pub page: PageQuery<'a>,
    /// Owner open ID, independent of the ownership filter.
    pub owner_id: Option<&'a str>,
    /// Fuzzy match against the app name or description.
    pub keyword: Option<&'a str>,
    /// Known values: `all`, `mine`, `shared`. Other values reach the platform.
    pub ownership: Option<&'a str>,
    /// Known values: `html`, `frontend`, `full_stack`.
    pub app_type: Option<&'a str>,
}

impl<'a> ListAppQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn owner_id(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.owner_id = value.into();
        self
    }

    pub fn keyword(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.keyword = value.into();
        self
    }

    pub fn ownership(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.ownership = value.into();
        self
    }

    pub fn app_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.app_type = value.into();
        self
    }
}

/// Query parameters for listing Base-to-database sync tasks.
///
/// The sync configuration itself remains open-ended JSON because the upstream
/// CLI is the current contract source and the API is not yet present in the
/// pinned Go SDK catalog.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct ListDbSyncQuery<'a> {
    pub app_id: &'a str,
    pub page: PageQuery<'a>,
    pub mode: Option<&'a str>,
    pub status: Option<&'a str>,
    pub table_name: Option<&'a str>,
    pub env: Option<&'a str>,
}

impl<'a> ListDbSyncQuery<'a> {
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            page: PageQuery::new(),
            mode: None,
            status: None,
            table_name: None,
            env: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn mode(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.mode = value.into();
        self
    }

    pub fn status(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.status = value.into();
        self
    }

    pub fn table_name(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.table_name = value.into();
        self
    }

    pub fn env(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.env = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct DownloadAppStorageQuery<'a> {
    pub app_id: &'a str,
    pub file_key: Option<&'a str>,
    pub file_url: Option<&'a str>,
}

/// Query parameters for listing files in a Spark app's storage.
///
/// Timestamps are forwarded in the platform's RFC 3339 format. The SDK does
/// not interpret relative dates or normalize them to a local timezone.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct ListFilesAppStorageQuery<'a> {
    pub app_id: &'a str,
    pub page: PageQuery<'a>,
    pub name: Option<&'a str>,
    pub path: Option<&'a str>,
    pub content_type: Option<&'a str>,
    pub size_gt: Option<i64>,
    pub size_lt: Option<i64>,
    pub uploaded_since: Option<&'a str>,
    pub uploaded_until: Option<&'a str>,
}

impl<'a> ListFilesAppStorageQuery<'a> {
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            ..Default::default()
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn name(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.name = value.into();
        self
    }

    pub fn path(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.path = value.into();
        self
    }

    pub fn content_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.content_type = value.into();
        self
    }

    pub fn size_gt(mut self, value: impl Into<Option<i64>>) -> Self {
        self.size_gt = value.into();
        self
    }

    pub fn size_lt(mut self, value: impl Into<Option<i64>>) -> Self {
        self.size_lt = value.into();
        self
    }

    pub fn uploaded_since(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.uploaded_since = value.into();
        self
    }

    pub fn uploaded_until(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.uploaded_until = value.into();
        self
    }
}

/// Query parameters for looking up one Spark storage file by its remote path.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct GetFileAppStorageQuery<'a> {
    pub app_id: &'a str,
    pub path: &'a str,
}

impl<'a> GetFileAppStorageQuery<'a> {
    pub fn new(app_id: &'a str, path: &'a str) -> Self {
        Self { app_id, path }
    }
}

impl<'a> DownloadAppStorageQuery<'a> {
    pub fn new(app_id: &'a str) -> Self {
        Self {
            app_id,
            file_key: None,
            file_url: None,
        }
    }

    pub fn file_key(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.file_key = value.into();
        self
    }

    pub fn file_url(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.file_url = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SparkRecordQuery<'a> {
    pub app_id: &'a str,
    pub table_name: &'a str,
    pub page: PageQuery<'a>,
    pub select: Option<&'a str>,
    pub filter: Option<&'a str>,
    pub order: Option<&'a str>,
    pub env: Option<&'a str>,
    pub user_identifier_type: Option<&'a str>,
}

impl<'a> SparkRecordQuery<'a> {
    pub fn new(app_id: &'a str, table_name: &'a str) -> Self {
        Self {
            app_id,
            table_name,
            page: PageQuery::new(),
            select: None,
            filter: None,
            order: None,
            env: None,
            user_identifier_type: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn select(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.select = value.into();
        self
    }

    pub fn filter(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.filter = value.into();
        self
    }

    pub fn order(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.order = value.into();
        self
    }

    pub fn env(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.env = value.into();
        self
    }

    pub fn user_identifier_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_identifier_type = value.into();
        self
    }

    fn path_pairs(&self) -> [(&'static str, &'a str); 2] {
        [("app_id", self.app_id), ("table_name", self.table_name)]
    }

    fn query_pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = Vec::new();
        if let Some(page_size) = self.page.page_size {
            pairs.push(("page_size", page_size.to_string()));
        }
        if let Some(page_token) = self.page.page_token {
            pairs.push(("page_token", page_token.to_string()));
        }
        if let Some(select) = self.select {
            pairs.push(("select", select.to_string()));
        }
        if let Some(filter) = self.filter {
            pairs.push(("filter", filter.to_string()));
        }
        if let Some(order) = self.order {
            pairs.push(("order", order.to_string()));
        }
        if let Some(env) = self.env {
            pairs.push(("env", env.to_string()));
        }
        if let Some(user_identifier_type) = self.user_identifier_type {
            pairs.push(("user_identifier_type", user_identifier_type.to_string()));
        }
        pairs
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SparkTableMutationQuery<'a> {
    pub app_id: &'a str,
    pub table_name: &'a str,
    pub body: &'a crate::JsonValue,
    pub filter: Option<&'a str>,
    pub env: Option<&'a str>,
    pub columns: Option<&'a str>,
    pub on_conflict: Option<&'a str>,
    pub user_identifier_type: Option<&'a str>,
}

impl<'a> SparkTableMutationQuery<'a> {
    pub fn new(app_id: &'a str, table_name: &'a str, body: &'a crate::JsonValue) -> Self {
        Self {
            app_id,
            table_name,
            body,
            filter: None,
            env: None,
            columns: None,
            on_conflict: None,
            user_identifier_type: None,
        }
    }

    pub fn filter(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.filter = value.into();
        self
    }

    pub fn env(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.env = value.into();
        self
    }

    pub fn columns(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.columns = value.into();
        self
    }

    pub fn on_conflict(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.on_conflict = value.into();
        self
    }

    pub fn user_identifier_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_identifier_type = value.into();
        self
    }

    fn path_pairs(&self) -> [(&'static str, &'a str); 2] {
        [("app_id", self.app_id), ("table_name", self.table_name)]
    }

    fn query_pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = Vec::new();
        if let Some(filter) = self.filter {
            pairs.push(("filter", filter.to_string()));
        }
        if let Some(env) = self.env {
            pairs.push(("env", env.to_string()));
        }
        if let Some(columns) = self.columns {
            pairs.push(("columns", columns.to_string()));
        }
        if let Some(on_conflict) = self.on_conflict {
            pairs.push(("on_conflict", on_conflict.to_string()));
        }
        if let Some(user_identifier_type) = self.user_identifier_type {
            pairs.push(("user_identifier_type", user_identifier_type.to_string()));
        }
        pairs
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SparkViewRecordQuery<'a> {
    pub app_id: &'a str,
    pub view_name: &'a str,
    pub page: PageQuery<'a>,
    pub select: Option<&'a str>,
    pub filter: Option<&'a str>,
    pub order: Option<&'a str>,
    pub env: Option<&'a str>,
    pub user_identifier_type: Option<&'a str>,
}

impl<'a> SparkViewRecordQuery<'a> {
    pub fn new(app_id: &'a str, view_name: &'a str) -> Self {
        Self {
            app_id,
            view_name,
            page: PageQuery::new(),
            select: None,
            filter: None,
            order: None,
            env: None,
            user_identifier_type: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn select(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.select = value.into();
        self
    }

    pub fn filter(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.filter = value.into();
        self
    }

    pub fn order(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.order = value.into();
        self
    }

    pub fn env(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.env = value.into();
        self
    }

    pub fn user_identifier_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_identifier_type = value.into();
        self
    }

    fn path_pairs(&self) -> [(&'static str, &'a str); 2] {
        [("app_id", self.app_id), ("view_name", self.view_name)]
    }

    fn query_pairs(&self) -> Vec<(&'static str, String)> {
        let mut pairs = Vec::new();
        if let Some(page_size) = self.page.page_size {
            pairs.push(("page_size", page_size.to_string()));
        }
        if let Some(page_token) = self.page.page_token {
            pairs.push(("page_token", page_token.to_string()));
        }
        if let Some(select) = self.select {
            pairs.push(("select", select.to_string()));
        }
        if let Some(filter) = self.filter {
            pairs.push(("filter", filter.to_string()));
        }
        if let Some(order) = self.order {
            pairs.push(("order", order.to_string()));
        }
        if let Some(env) = self.env {
            pairs.push(("env", env.to_string()));
        }
        if let Some(user_identifier_type) = self.user_identifier_type {
            pairs.push(("user_identifier_type", user_identifier_type.to_string()));
        }
        pairs
    }
}

pub struct AppResource<'a> {
    config: &'a Config,
}

/// Parameters for creating a Spark app release.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct CreateAppReleaseRequest<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apply_reason: Option<&'a str>,
}

impl<'a> CreateAppReleaseRequest<'a> {
    pub fn new() -> Self {
        Self {
            branch: None,
            apply_reason: None,
        }
    }
    pub fn branch(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.branch = value.into();
        self
    }
    pub fn apply_reason(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.apply_reason = value.into();
        self
    }
}

impl Default for CreateAppReleaseRequest<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// Query parameters for listing Spark app releases.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct ListAppReleaseQuery<'a> {
    pub page: PageQuery<'a>,
    pub status: Option<&'a str>,
}

impl<'a> ListAppReleaseQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }
    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    /// Filter server-side by release status, such as `publishing`, `finished`, or `failed`.
    pub fn status(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.status = value.into();
        self
    }
}

/// Base-to-database sync task operations.
///
/// All endpoints currently require a user access token. Request and response
/// schemas are deliberately represented as serializable/generic JSON until an
/// authoritative OpenAPI schema is published by an SDK catalog.
pub struct DbSyncResource<'a> {
    config: &'a Config,
}

impl<'a> DbSyncResource<'a> {
    pub async fn create(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<CreateDbSyncResp, LarkError> {
        let body = crate::JsonValue::from_serializable(body)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/db/sync_create",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .send_json()
        .await
    }

    pub async fn list(
        &self,
        query: &ListDbSyncQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListDbSyncResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/db/sync_list",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", query.app_id)
        .page_query(query.page)
        .query("mode", query.mode)
        .query("status", query.status)
        .query("table", query.table_name)
        .query("env", query.env)
        .send_json()
        .await
    }

    pub async fn get(
        &self,
        app_id: &str,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<GetDbSyncResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/db/sync_task",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .query("task_id", task_id)
        .send_json()
        .await
    }

    pub async fn update(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<UpdateDbSyncResp, LarkError> {
        let body = crate::JsonValue::from_serializable(body)?;
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/spark/v1/apps/:app_id/db/sync_update",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .send_json()
        .await
    }

    pub async fn enable(
        &self,
        app_id: &str,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<EnableDbSyncResp, LarkError> {
        let body = crate::JsonValue::from_serializable(serde_json::json!({ "task_id": task_id }))?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/db/sync_enable",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .send_json()
        .await
    }

    pub async fn disable(
        &self,
        app_id: &str,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<DisableDbSyncResp, LarkError> {
        let body = crate::JsonValue::from_serializable(serde_json::json!({ "task_id": task_id }))?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/db/sync_disable",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .send_json()
        .await
    }

    pub async fn delete(
        &self,
        app_id: &str,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteDbSyncResp, LarkError> {
        let body = crate::JsonValue::from_serializable(serde_json::json!({ "task_id": task_id }))?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/db/sync_del",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .send_json()
        .await
    }
}

impl<'a> AppResource<'a> {
    /// Create a release for a Spark app.
    ///
    /// Submit once. If the outcome is unclear, check release history before
    /// submitting again.
    pub async fn create_release(
        &self,
        app_id: &str,
        request: &CreateAppReleaseRequest<'_>,
        option: &RequestOption,
    ) -> Result<CreateAppReleaseResp, LarkError> {
        let body = crate::JsonValue::from_serializable(request)?;
        let (api_resp, raw) = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/releases",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .without_replay()
        .send()
        .await?;
        let (api_resp, code_error, data) = parse_v2(api_resp, raw);
        Ok(CreateAppReleaseResp {
            api_resp,
            code_error,
            data,
        })
    }

    /// Get release status and approval details.
    pub async fn get_release(
        &self,
        app_id: &str,
        release_id: &str,
        option: &RequestOption,
    ) -> Result<GetAppReleaseResp, LarkError> {
        let response = RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/releases/:release_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .path_param("release_id", release_id)
        .send_json()
        .await?;
        Ok(GetAppReleaseResp {
            api_resp: response.api_resp,
            code_error: response.code_error,
            data: response.data.as_ref().and_then(AppReleaseDetail::from_data),
        })
    }

    /// List releases for a Spark app.
    pub async fn list_releases(
        &self,
        app_id: &str,
        query: &ListAppReleaseQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListAppReleaseResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/releases",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .page_query(query.page)
        .query(
            "status",
            query
                .status
                .map(str::trim)
                .filter(|value| !value.is_empty()),
        )
        .send_json()
        .await
    }

    /// Stream app source using an explicit user or tenant token with `spark:app:read`.
    ///
    /// Only 2xx responses marked `application/zip`, `application/octet-stream`,
    /// `application/x-zip-compressed`, `binary/octet-stream`, or
    /// `application/force-download` are accepted (case-insensitive, ignoring
    /// parameters). Other bodies, including those with no Content-Type, are read
    /// up to 4 KiB and returned as [`ExportAppError::InvalidResponse`].
    /// This validates response metadata, not ZIP contents. No files are created.
    pub async fn export(
        &self,
        locator: ExportAppLocator<'_>,
        option: &RequestOption,
    ) -> Result<DownloadStreamResp, ExportAppError> {
        let (ExportAppLocator::AppId(value) | ExportAppLocator::MetaToken(value)) = locator;
        if value.trim().is_empty() {
            return Err(
                LarkError::IllegalParam("app export locator must not be empty".into()).into(),
            );
        }
        require_app_reader(option)?;
        validate_authorization(self.config, option)?;
        const ERROR_LIMIT: usize = 4096;
        let mut response = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/export",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .json_body(&locator)?
        .download_stream_with_error_limit(Some(ERROR_LIMIT))
        .await?;
        let content_type = response
            .api_resp
            .header
            .get(http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        if (200..300).contains(&response.api_resp.status_code)
            && (content_type.eq_ignore_ascii_case("application/zip")
                || content_type.eq_ignore_ascii_case("application/octet-stream")
                || content_type.eq_ignore_ascii_case("application/x-zip-compressed")
                || content_type.eq_ignore_ascii_case("binary/octet-stream")
                || content_type.eq_ignore_ascii_case("application/force-download"))
        {
            return Ok(response);
        }
        let mut body = Vec::new();
        while body.len() < ERROR_LIMIT {
            let Some(chunk) = response.body.next_chunk().await? else {
                break;
            };
            body.extend_from_slice(&chunk[..chunk.len().min(ERROR_LIMIT - body.len())]);
        }
        let code_error = serde_json::from_slice::<crate::resp::CodeError>(&body)
            .ok()
            .filter(|error| !error.success())
            .map(Box::new);
        response.api_resp.raw_body = body;
        Err(ExportAppError::InvalidResponse {
            api_resp: Box::new(response.api_resp),
            code_error,
        })
    }

    pub async fn create(
        &self,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<CreateAppResp, LarkError> {
        let body = crate::JsonValue::from_serializable(body)?;
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PostSparkV1Apps,
                EMPTY_PARAMS,
                EMPTY_PARAMS,
                Some(&body),
                option,
            )
            .await
    }

    pub async fn get_app_visibility(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<GetAppVisibilityAppResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::GetSparkV1AppsByAppIdAccessScope,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                None,
                option,
            )
            .await
    }

    pub async fn icon(
        &self,
        body: Vec<FormDataField>,
        option: &RequestOption,
    ) -> Result<IconAppResp, LarkError> {
        GoCompatibility::new(self.config)
            .request(
                GoCompatibilityEndpoint::PostSparkV1Icon,
                EMPTY_PARAMS,
                EMPTY_PARAMS,
                Some(ReqBody::FormData(body)),
                option,
            )
            .await
    }

    pub async fn list(
        &self,
        query: &SparkPageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListAppResp, LarkError> {
        self.list_with_query(
            &ListAppQuery {
                page: query.page,
                ..Default::default()
            },
            option,
        )
        .await
    }

    /// List visible apps using server-side filters and an explicit user or tenant token with
    /// `spark:app:read`. Pagination and complete response fields are preserved.
    /// An explicitly blank or non-`ou_` owner is rejected before sending.
    pub async fn list_with_query(
        &self,
        query: &ListAppQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListAppResp, LarkError> {
        require_app_reader(option)?;
        validate_json_options(self.config, option)?;
        let owner_id = query.owner_id.map(str::trim);
        if owner_id.is_some_and(|owner| !owner.starts_with("ou_")) {
            return Err(LarkError::IllegalParam(
                "owner_id must be an open ID starting with ou_".into(),
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .page_query(query.page)
        .query("owner_id", owner_id)
        .query("keyword", query.keyword)
        .query("ownership", query.ownership)
        .query("app_type", query.app_type)
        .send_json()
        .await
    }

    /// Delete a caller-selected app using its real `app_` ID and a user token.
    /// Sends once even when retries are configured; an ambiguous failure must
    /// not trigger an automatic repeat. Deletion takes effect asynchronously.
    /// Only `data.in_trash=true` confirms recoverability; a missing field is
    /// preserved on success. No name check or meta-token lookup is performed.
    /// See the module documentation for credential scopes and response semantics.
    pub async fn delete(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteAppResp, LarkError> {
        require_app_user(option)?;
        let app_id = app_id.trim();
        if !app_id.starts_with("app_") {
            return Err(LarkError::IllegalParam(
                "app_id must be a Spark app ID starting with app_".into(),
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/spark/v1/apps/:app_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .without_replay()
        .send_json()
        .await
    }

    pub async fn patch(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<PatchAppResp, LarkError> {
        let body = crate::JsonValue::from_serializable(body)?;
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PatchSparkV1AppsByAppId,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                Some(&body),
                option,
            )
            .await
    }

    /// Read database usage and quota with a user token and `spark:app:read`.
    ///
    /// An unset environment is omitted from the request for server-side
    /// selection. The response preserves platform fields, including zero quotas
    /// and unknown fields, without CLI-style rounding or projection.
    pub async fn get_db_quota(
        &self,
        query: &GetDbQuotaQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetDbQuotaResp, LarkError> {
        if option
            .user_access_token
            .as_deref()
            .is_none_or(|token| token.trim().is_empty())
        {
            return Err(LarkError::IllegalParam(
                "Spark database quota requires a user access token".into(),
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/db/quota",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", query.app_id)
        .query("env", query.env)
        .send_json()
        .await
    }

    /// Preview pending dev-to-online schema changes without applying them.
    ///
    /// The platform requires a user token with `spark:app:write`, even though
    /// this operation does not apply the returned changes.
    pub async fn preview_db_migration(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<PreviewDbMigrationResp, LarkError> {
        require_db_migration_user_access_token(option)?;
        let body = crate::JsonValue::from_serializable(serde_json::json!({ "dry_run": true }))?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/db/env_migrate",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .send_json()
        .await
    }

    /// Apply pending dev-to-online schema changes.
    ///
    /// Applying a migration is irreversible. The response may represent
    /// synchronous completion or contain a task ID for caller-owned polling.
    pub async fn apply_db_migration(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<ApplyDbMigrationResp, LarkError> {
        require_db_migration_user_access_token(option)?;
        let body = crate::JsonValue::from_serializable(serde_json::json!({ "dry_run": false }))?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/db/env_migrate",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(&body)?
        .without_replay()
        .send_json()
        .await
    }

    /// Read one database migration task without automatic polling.
    pub async fn get_db_migration_status(
        &self,
        app_id: &str,
        task_id: &str,
        option: &RequestOption,
    ) -> Result<GetDbMigrationStatusResp, LarkError> {
        require_db_migration_user_access_token(option)?;
        if task_id.trim().is_empty() {
            return Err(LarkError::IllegalParam(
                "Spark database migration task ID must not be empty".into(),
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/db/env_migrate_status",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .query("task_id", Some(task_id))
        .send_json()
        .await
    }

    pub async fn sql_commands(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<SqlCommandsAppResp, LarkError> {
        let body = crate::JsonValue::from_serializable(body)?;
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PostSparkV1AppsByAppIdSqlCommands,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                Some(&body),
                option,
            )
            .await
    }

    pub async fn update_app_visibility(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<UpdateAppVisibilityAppResp, LarkError> {
        let body = crate::JsonValue::from_serializable(body)?;
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PutSparkV1AppsByAppIdAccessScope,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                Some(&body),
                option,
            )
            .await
    }

    pub async fn upload_html_code_and_release(
        &self,
        app_id: &str,
        body: Vec<FormDataField>,
        option: &RequestOption,
    ) -> Result<UploadHtmlCodeAndReleaseAppResp, LarkError> {
        GoCompatibility::new(self.config)
            .request(
                GoCompatibilityEndpoint::PostSparkV1AppsByAppIdUploadAndReleaseHtmlCode,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                Some(ReqBody::FormData(body)),
                option,
            )
            .await
    }
}

pub struct AppEnumResource<'a> {
    config: &'a Config,
}

impl<'a> AppEnumResource<'a> {
    pub async fn get_enum_detail(
        &self,
        app_id: &str,
        enum_name: &str,
        option: &RequestOption,
    ) -> Result<GetEnumDetailAppEnumResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::GetSparkV1AppsByAppIdEnumsByEnumName,
                [("app_id", app_id), ("enum_name", enum_name)],
                EMPTY_PARAMS,
                None,
                option,
            )
            .await
    }

    pub async fn get_enum_list(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<GetEnumListAppEnumResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::GetSparkV1AppsByAppIdEnums,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                None,
                option,
            )
            .await
    }
}

pub struct AppStorageResource<'a> {
    config: &'a Config,
}

impl<'a> AppStorageResource<'a> {
    /// List files stored by a Spark app.
    pub async fn list_files(
        &self,
        query: &ListFilesAppStorageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListFilesAppStorageResp, LarkError> {
        require_storage_user_access_token(option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/storage/file_list",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", query.app_id)
        .page_query(query.page)
        .query("name", query.name)
        .query("path", query.path)
        .query("type", query.content_type)
        .query("size_gt", query.size_gt)
        .query("size_lt", query.size_lt)
        .query("uploaded_since", query.uploaded_since)
        .query("uploaded_until", query.uploaded_until)
        .send_json()
        .await
    }

    /// Get one Spark storage file's metadata by its remote path.
    pub async fn get_file(
        &self,
        query: &GetFileAppStorageQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetFileAppStorageResp, LarkError> {
        require_storage_user_access_token(option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/storage/file",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", query.app_id)
        .query("path", query.path)
        .send_json()
        .await
    }

    /// Create a temporary signed download URL for a storage file.
    pub async fn sign_file(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<SignFileAppStorageResp, LarkError> {
        require_storage_user_access_token(option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/storage/file_sign",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(body)?
        .send_json()
        .await
    }

    /// Get the app's file-storage usage and quota reported by the platform.
    pub async fn get_file_quota(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<GetFileQuotaAppStorageResp, LarkError> {
        require_storage_user_access_token(option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/storage/file_quota",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .send_json()
        .await
    }

    /// Request a presigned upload URL and its upload ID.
    ///
    /// Upload the bytes to the returned external URL yourself, then pass its
    /// returned ETag to [`Self::upload_file_callback`]. The SDK intentionally
    /// does not forward Lark credentials to that URL.
    pub async fn pre_upload_file(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<PreUploadFileAppStorageResp, LarkError> {
        require_storage_user_access_token(option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/storage/file_pre_upload",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(body)?
        .send_json()
        .await
    }

    /// Register a presigned upload using its platform-issued upload ID and ETag.
    pub async fn upload_file_callback(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<UploadFileCallbackAppStorageResp, LarkError> {
        require_storage_user_access_token(option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/storage/file_upload_callback",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(body)?
        .send_json()
        .await
    }

    /// Delete storage files by path.
    ///
    /// Successful transport only means the batch endpoint accepted the request;
    /// inspect the platform's per-item results in `data` for partial failures.
    pub async fn batch_remove_files(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<BatchRemoveFilesAppStorageResp, LarkError> {
        require_storage_user_access_token(option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/storage/file_batch_remove",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .json_body(body)?
        .send_json()
        .await
    }

    pub async fn download_by_query(
        &self,
        query: &DownloadAppStorageQuery<'_>,
        option: &RequestOption,
    ) -> Result<DownloadResp, LarkError> {
        validate_path_id("app_id", query.app_id)?;
        validate_authorization(self.config, option)?;
        require_storage_user_access_token(option)?;
        let provided = |value: &&str| !value.trim().is_empty();
        let key = query.file_key.filter(provided);
        let url = query.file_url.filter(provided);
        if key.is_none() && url.is_none() {
            return Err(LarkError::IllegalParam(
                "file_key or file_url is required".into(),
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/storage",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", query.app_id)
        .retry_same_request()
        .query("file_key", key)
        .query("file_url", url)
        .download_checked(crate::transport::SensitiveResource::PrivateOperation(
            "/open-apis/spark/v1/apps/:app_id/storage",
        ))
        .await
    }

    pub async fn upload(
        &self,
        app_id: &str,
        body: Vec<FormDataField>,
        option: &RequestOption,
    ) -> Result<UploadAppStorageResp, LarkError> {
        GoCompatibility::new(self.config)
            .request(
                GoCompatibilityEndpoint::PostSparkV1AppsByAppIdStorageUpload,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                Some(ReqBody::FormData(body)),
                option,
            )
            .await
    }

    pub async fn upload_complete(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<UploadCompleteAppStorageResp, LarkError> {
        let body = crate::JsonValue::from_serializable(body)?;
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PostSparkV1AppsByAppIdStorageUploadComplete,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                Some(&body),
                option,
            )
            .await
    }

    pub async fn upload_initialize(
        &self,
        app_id: &str,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<UploadInitializeAppStorageResp, LarkError> {
        let body = crate::JsonValue::from_serializable(body)?;
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PostSparkV1AppsByAppIdStorageUploadInitialize,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                Some(&body),
                option,
            )
            .await
    }

    pub async fn upload_part(
        &self,
        app_id: &str,
        body: Vec<FormDataField>,
        option: &RequestOption,
    ) -> Result<UploadPartAppStorageResp, LarkError> {
        GoCompatibility::new(self.config)
            .request(
                GoCompatibilityEndpoint::PostSparkV1AppsByAppIdStorageUploadPart,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                Some(ReqBody::FormData(body)),
                option,
            )
            .await
    }
}

fn require_storage_user_access_token(option: &RequestOption) -> Result<(), LarkError> {
    if option
        .user_access_token
        .as_deref()
        .is_none_or(|token| token.trim().is_empty())
    {
        return Err(LarkError::IllegalParam(
            "Spark storage management requires a user access token".into(),
        ));
    }
    Ok(())
}

fn require_db_migration_user_access_token(option: &RequestOption) -> Result<(), LarkError> {
    if option
        .user_access_token
        .as_deref()
        .is_none_or(|token| token.trim().is_empty())
    {
        return Err(LarkError::IllegalParam(
            "Spark database migration requires a user access token".into(),
        ));
    }
    Ok(())
}

pub struct AppTableResource<'a> {
    config: &'a Config,
}

impl<'a> AppTableResource<'a> {
    pub async fn batch_update_table_records(
        &self,
        query: &SparkTableMutationQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchUpdateTableRecordsAppTableResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PatchSparkV1AppsByAppIdTablesByTableNameRecordsBatchUpdate,
                query.path_pairs(),
                query.query_pairs(),
                Some(query.body),
                option,
            )
            .await
    }

    pub async fn delete_table_records(
        &self,
        query: &SparkTableMutationQuery<'_>,
        option: &RequestOption,
    ) -> Result<DeleteTableRecordsAppTableResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::DeleteSparkV1AppsByAppIdTablesByTableNameRecords,
                query.path_pairs(),
                query.query_pairs(),
                Some(query.body),
                option,
            )
            .await
    }

    pub async fn get_table_detail(
        &self,
        app_id: &str,
        table_name: &str,
        option: &RequestOption,
    ) -> Result<GetTableDetailAppTableResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::GetSparkV1AppsByAppIdTablesByTableName,
                [("app_id", app_id), ("table_name", table_name)],
                EMPTY_PARAMS,
                None,
                option,
            )
            .await
    }

    pub async fn get_table_list(
        &self,
        app_id: &str,
        option: &RequestOption,
    ) -> Result<GetTableListAppTableResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::GetSparkV1AppsByAppIdTables,
                [("app_id", app_id)],
                EMPTY_PARAMS,
                None,
                option,
            )
            .await
    }

    pub async fn get_table_record_list(
        &self,
        query: &SparkRecordQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetTableRecordListAppTableResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::GetSparkV1AppsByAppIdTablesByTableNameRecords,
                query.path_pairs(),
                query.query_pairs(),
                None,
                option,
            )
            .await
    }

    pub async fn patch_table_records(
        &self,
        query: &SparkTableMutationQuery<'_>,
        option: &RequestOption,
    ) -> Result<PatchTableRecordsAppTableResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PatchSparkV1AppsByAppIdTablesByTableNameRecords,
                query.path_pairs(),
                query.query_pairs(),
                Some(query.body),
                option,
            )
            .await
    }

    pub async fn post_table_records(
        &self,
        query: &SparkTableMutationQuery<'_>,
        option: &RequestOption,
    ) -> Result<PostTableRecordsAppTableResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PostSparkV1AppsByAppIdTablesByTableNameRecords,
                query.path_pairs(),
                query.query_pairs(),
                Some(query.body),
                option,
            )
            .await
    }
}

pub struct AppViewResource<'a> {
    config: &'a Config,
}

impl<'a> AppViewResource<'a> {
    pub async fn get_view_record_list(
        &self,
        app_id: &str,
        view_name: &str,
        page_size: Option<i32>,
        page_token: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetViewRecordListAppViewResp, LarkError> {
        let query = SparkViewRecordQuery::new(app_id, view_name)
            .page_size(page_size)
            .page_token(page_token);
        self.get_view_record_list_by_query(&query, option).await
    }

    pub async fn get_view_record_list_by_query(
        &self,
        query: &SparkViewRecordQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetViewRecordListAppViewResp, LarkError> {
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::GetSparkV1AppsByAppIdViewsByViewNameRecords,
                query.path_pairs(),
                query.query_pairs(),
                None,
                option,
            )
            .await
    }
}

pub struct DirectoryUserResource<'a> {
    config: &'a Config,
}

impl<'a> DirectoryUserResource<'a> {
    pub async fn id_convert(
        &self,
        body: &impl Serialize,
        option: &RequestOption,
    ) -> Result<IdConvertDirectoryUserResp, LarkError> {
        let body = crate::JsonValue::from_serializable(body)?;
        GoCompatibility::new(self.config)
            .request_json(
                GoCompatibilityEndpoint::PostSparkV1DirectoryUserIdConvert,
                EMPTY_PARAMS,
                EMPTY_PARAMS,
                Some(&body),
                option,
            )
            .await
    }
}

pub struct V1<'a> {
    pub session: SessionResource<'a>,
    pub app: AppResource<'a>,
    /// Product-wide usage permissions.
    pub app_available_scope: AppAvailableScopeResource<'a>,
    pub db_sync: DbSyncResource<'a>,
    pub db_audit: DbAuditResource<'a>,
    /// Runtime cache entries for a Spark application.
    pub cache: CacheResource<'a>,
    /// Environment variables for a Spark app.
    pub env_var: EnvVarResource<'a>,
    pub openapi_key: OpenApiKeyResource<'a>,
    pub automation: AutomationResource<'a>,
    pub collaborator: CollaboratorResource<'a>,
    /// Application roles and their membership.
    pub role: RoleResource<'a>,
    pub lark_integration: LarkIntegrationResource<'a>,
    pub app_enum: AppEnumResource<'a>,
    pub app_storage: AppStorageResource<'a>,
    pub app_table: AppTableResource<'a>,
    pub app_view: AppViewResource<'a>,
    pub directory_user: DirectoryUserResource<'a>,
    config: &'a Config,
}

impl<'a> V1<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self {
            session: SessionResource { config },
            app: AppResource { config },
            app_available_scope: AppAvailableScopeResource { config },
            db_sync: DbSyncResource { config },
            db_audit: DbAuditResource { config },
            cache: CacheResource { config },
            env_var: EnvVarResource { config },
            openapi_key: OpenApiKeyResource { config },
            automation: AutomationResource { config },
            collaborator: CollaboratorResource { config },
            role: RoleResource { config },
            lark_integration: LarkIntegrationResource { config },
            app_enum: AppEnumResource { config },
            app_storage: AppStorageResource { config },
            app_table: AppTableResource { config },
            app_view: AppViewResource { config },
            directory_user: DirectoryUserResource { config },
            config,
        }
    }

    pub fn go_compatibility(&self) -> GoCompatibility<'a> {
        GoCompatibility::new(self.config)
    }

    /// Deprecated name for [`Self::go_compatibility`].
    #[deprecated(note = "use go_compatibility")]
    pub fn go_v397(&self) -> GoCompatibility<'a> {
        self.go_compatibility()
    }
}
