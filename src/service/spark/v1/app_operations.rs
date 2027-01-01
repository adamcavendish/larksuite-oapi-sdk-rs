use super::{
    AppEnumResource, AppResource, AppStorageResource, AppTableResource, AppViewResource,
    DirectoryUserResource,
};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    RestRequest, validate_path_id, validate_user_json, validate_user_or_tenant_json,
};

/// App.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct App {
    /// App ID.
    #[serde(default)]
    pub app_id: Option<String>,
    /// App type.
    #[serde(default)]
    pub app_type: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Icon URL.
    #[serde(default)]
    pub icon_url: Option<String>,
    /// Created at.
    #[serde(default)]
    pub created_at: Option<String>,
    /// Updated at.
    #[serde(default)]
    pub updated_at: Option<String>,
    /// Is published.
    #[serde(default)]
    pub is_published: Option<bool>,
    /// Online URL.
    #[serde(default)]
    pub online_url: Option<String>,
    /// Meta token.
    #[serde(default)]
    pub meta_token: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
    /// Owner ID.
    #[serde(default)]
    pub owner_id: Option<String>,
    /// Creator ID.
    #[serde(default)]
    pub creator_id: Option<String>,
    /// Admin IDs.
    #[serde(default)]
    pub admin_ids: Option<Vec<String>>,
    /// Developer IDs.
    #[serde(default)]
    pub developer_ids: Option<Vec<String>>,
    /// Meta doc type.
    #[serde(default)]
    pub meta_doc_type: Option<String>,
    /// Badge status.
    #[serde(default)]
    pub badge_status: Option<String>,
}
redacted_debug!(App);

/// App enum.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct AppEnum {
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Options.
    #[serde(default)]
    pub options: Option<Vec<String>>,
    /// Created at.
    #[serde(default)]
    pub created_at: Option<i64>,
}
redacted_debug!(AppEnum);

/// Apply config.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct ApplyConfig {
    /// Enabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Approvers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approvers: Option<Vec<String>>,
}
redacted_debug!(ApplyConfig);

/// Request body for batch update table records app table.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct BatchUpdateTableRecordsAppTableReqBody {
    /// A JSON array of up to 500 records encoded as a string.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub records: Option<String>,
}
redacted_debug!(BatchUpdateTableRecordsAppTableReqBody);

/// Response data for batch update table records app table.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct BatchUpdateTableRecordsAppTableRespData {
    /// Record IDs.
    #[serde(default)]
    pub record_ids: Option<Vec<String>>,
}
redacted_debug!(BatchUpdateTableRecordsAppTableRespData);

/// Create app access scope result.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateAppAccessScopeResult {
    /// Applied.
    #[serde(default)]
    pub applied: Option<bool>,
    /// Reason code.
    #[serde(default)]
    pub reason_code: Option<String>,
    /// Message.
    #[serde(default)]
    pub message: Option<String>,
}
redacted_debug!(CreateAppAccessScopeResult);

/// Request body for create app.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CreateAppReqBody {
    /// Name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// App type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_type: Option<String>,
    /// Description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Icon URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    /// Source agent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_agent: Option<String>,
    /// Idempotent key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idempotent_key: Option<String>,
    /// Access scope.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access_scope: Option<String>,
}
redacted_debug!(CreateAppReqBody);

/// Response data for create app.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateAppRespData {
    /// App.
    #[serde(default)]
    pub app: Option<App>,
    /// Access scope result.
    #[serde(default)]
    pub access_scope_result: Option<CreateAppAccessScopeResult>,
}
redacted_debug!(CreateAppRespData);

/// Response data for get app visibility app.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetAppVisibilityAppRespData {
    /// Scope.
    #[serde(default)]
    pub scope: Option<String>,
    /// Users.
    #[serde(default)]
    pub users: Option<Vec<String>>,
    /// Departments.
    #[serde(default)]
    pub departments: Option<Vec<String>>,
    /// Chats.
    #[serde(default)]
    pub chats: Option<Vec<String>>,
    /// Apply config.
    #[serde(default)]
    pub apply_config: Option<ApplyConfig>,
    /// Require login.
    #[serde(default)]
    pub require_login: Option<bool>,
    /// Share scope type.
    #[serde(default)]
    pub share_scope_type: Option<i64>,
}
redacted_debug!(GetAppVisibilityAppRespData);

/// Response data for get enum detail app enum.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetEnumDetailAppEnumRespData {
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Description.
    #[serde(default)]
    pub description: Option<String>,
    /// Options.
    #[serde(default)]
    pub options: Option<Vec<String>>,
    /// Created at.
    #[serde(default)]
    pub created_at: Option<String>,
}
redacted_debug!(GetEnumDetailAppEnumRespData);

/// Response data for get enum list app enum.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetEnumListAppEnumRespData {
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<AppEnum>>,
}
redacted_debug!(GetEnumListAppEnumRespData);

/// Response data for get table record list app table.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetTableRecordListAppTableRespData {
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
    /// Total.
    #[serde(default)]
    pub total: Option<i64>,
    /// Items.
    #[serde(default)]
    pub items: Option<String>,
}
redacted_debug!(GetTableRecordListAppTableRespData);

/// Response data for get view record list app view.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetViewRecordListAppViewRespData {
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
    /// Total.
    #[serde(default)]
    pub total: Option<i64>,
    /// Items.
    #[serde(default)]
    pub items: Option<String>,
}
redacted_debug!(GetViewRecordListAppViewRespData);

/// Response data for icon app.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct IconAppRespData {
    /// Icon URL.
    #[serde(default)]
    pub icon_url: Option<String>,
}
redacted_debug!(IconAppRespData);

/// Request body for ID convert directory user.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct IdConvertDirectoryUserReqBody {
    /// ID convert type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_convert_type: Option<i64>,
    /// IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
}
redacted_debug!(IdConvertDirectoryUserReqBody);

/// Response data for ID convert directory user.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct IdConvertDirectoryUserRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<IdMapItem>>,
}
redacted_debug!(IdConvertDirectoryUserRespData);

/// ID map item.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct IdMapItem {
    /// Source ID.
    #[serde(default)]
    pub source_id: Option<String>,
    /// Target ID.
    #[serde(default)]
    pub target_id: Option<String>,
}
redacted_debug!(IdMapItem);

/// Request body for patch app.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct PatchAppReqBody {
    /// Name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Icon URL.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_url: Option<String>,
    /// Badge status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge_status: Option<String>,
}
redacted_debug!(PatchAppReqBody);

/// Response data for patch app.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct PatchAppRespData {
    /// App.
    #[serde(default)]
    pub app: Option<App>,
}
redacted_debug!(PatchAppRespData);

/// Request body for patch table records app table.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct PatchTableRecordsAppTableReqBody {
    /// A JSON object encoded as a string.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub record: Option<String>,
}
redacted_debug!(PatchTableRecordsAppTableReqBody);

/// Response data for patch table records app table.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct PatchTableRecordsAppTableRespData {
    /// Record IDs.
    #[serde(default)]
    pub record_ids: Option<Vec<String>>,
}
redacted_debug!(PatchTableRecordsAppTableRespData);

/// Request body for post table records app table.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct PostTableRecordsAppTableReqBody {
    /// A JSON array of up to 500 records encoded as a string.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub records: Option<String>,
}
redacted_debug!(PostTableRecordsAppTableReqBody);

/// Response data for post table records app table.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct PostTableRecordsAppTableRespData {
    /// Record IDs.
    #[serde(default)]
    pub record_ids: Option<Vec<String>>,
}
redacted_debug!(PostTableRecordsAppTableRespData);

/// Request body for update app visibility app.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct UpdateAppVisibilityAppReqBody {
    /// Users.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub users: Option<Vec<String>>,
    /// Departments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub departments: Option<Vec<String>>,
    /// Chats.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chats: Option<Vec<String>>,
    /// Apply config.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apply_config: Option<ApplyConfig>,
    /// Require login.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub require_login: Option<bool>,
    /// Scope.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// Share scope type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_scope_type: Option<i64>,
}
redacted_debug!(UpdateAppVisibilityAppReqBody);

/// Response data for upload app storage.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UploadAppStorageRespData {
    /// File key.
    #[serde(default)]
    pub file_key: Option<String>,
    /// File URL.
    #[serde(default)]
    pub file_url: Option<String>,
    /// File name.
    #[serde(default)]
    pub file_name: Option<String>,
    /// File size.
    #[serde(default)]
    pub file_size: Option<i64>,
    /// Mime type.
    #[serde(default)]
    pub mime_type: Option<String>,
}
redacted_debug!(UploadAppStorageRespData);

/// Request body for upload complete app storage.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct UploadCompleteAppStorageReqBody {
    /// Upload ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upload_id: Option<String>,
}
redacted_debug!(UploadCompleteAppStorageReqBody);

/// Response data for upload complete app storage.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UploadCompleteAppStorageRespData {
    /// File key.
    #[serde(default)]
    pub file_key: Option<String>,
    /// File URL.
    #[serde(default)]
    pub file_url: Option<String>,
    /// File name.
    #[serde(default)]
    pub file_name: Option<String>,
    /// File size.
    #[serde(default)]
    pub file_size: Option<i64>,
    /// Mime type.
    #[serde(default)]
    pub mime_type: Option<String>,
}
redacted_debug!(UploadCompleteAppStorageRespData);

/// Response data for upload HTML code and release app.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UploadHtmlCodeAndReleaseAppRespData {
    /// URL.
    #[serde(default)]
    pub url: Option<String>,
}
redacted_debug!(UploadHtmlCodeAndReleaseAppRespData);

/// Request body for upload initialize app storage.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct UploadInitializeAppStorageReqBody {
    /// File name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    /// File size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_size: Option<i64>,
    /// Mime type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
}
redacted_debug!(UploadInitializeAppStorageReqBody);

/// Response data for upload initialize app storage.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UploadInitializeAppStorageRespData {
    /// Upload ID.
    #[serde(default)]
    pub upload_id: Option<String>,
    /// Chunk size.
    #[serde(default)]
    pub chunk_size: Option<i64>,
    /// Chunk numbers.
    #[serde(default)]
    pub chunk_numbers: Option<i64>,
}
redacted_debug!(UploadInitializeAppStorageRespData);

/// A named multipart file for Spark icons, HTML archives and storage.
pub struct SparkUploadFile {
    /// Name sent on the file part.
    pub filename: String,
    /// Binary file contents.
    pub bytes: Vec<u8>,
}
redacted_debug!(SparkUploadFile);
impl SparkUploadFile {
    fn into_fields(self) -> Result<Vec<crate::req::FormDataField>, LarkError> {
        if self.filename.trim().is_empty() || self.bytes.is_empty() {
            return Err(LarkError::missing(
                "file",
                "file name and bytes are required",
            ));
        }
        Ok(crate::req::FormDataBuilder::new()
            .file("file", self.filename, self.bytes, None::<String>)
            .build())
    }
}
fn hex_digest(value: &str, digits: usize) -> bool {
    value.len() == digits && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// One complete storage upload up to 20 MiB.
pub struct UploadAppStorageReqBody {
    /// File and its storage name.
    pub file: SparkUploadFile,
    /// Optional SHA-256 digest of the file, in hexadecimal.
    pub check_sum: Option<String>,
}
redacted_debug!(UploadAppStorageReqBody);
impl UploadAppStorageReqBody {
    fn into_fields(self) -> Result<Vec<crate::req::FormDataField>, LarkError> {
        if self.file.bytes.len() > 20 * 1024 * 1024 {
            return Err(LarkError::out_of_range(
                "file",
                "use a chunked upload for files over 20 MiB",
            ));
        }
        let mut form =
            crate::req::FormDataBuilder::new().field("file_name", self.file.filename.clone());
        if let Some(digest) = self.check_sum {
            if !hex_digest(&digest, 64) {
                return Err(LarkError::invalid(
                    "check_sum",
                    "check_sum must be a hexadecimal SHA-256 digest",
                ));
            }
            form = form.field("check_sum", digest);
        }
        let mut fields = form.build();
        fields.extend(self.file.into_fields()?);
        Ok(fields)
    }
}
/// One chunk of an initialized Spark storage upload.
pub struct UploadPartAppStorageReqBody {
    /// ID returned by the initialization method.
    pub upload_id: String,
    /// One-based chunk number.
    pub chunk_index: u32,
    /// File part containing the chunk.
    pub file: SparkUploadFile,
    /// MD5 digest of this chunk supplied by the caller.
    pub chunk_check_sum: String,
}
redacted_debug!(UploadPartAppStorageReqBody);
impl UploadPartAppStorageReqBody {
    fn into_fields(self) -> Result<Vec<crate::req::FormDataField>, LarkError> {
        if self.upload_id.trim().is_empty()
            || self.chunk_index == 0
            || !hex_digest(&self.chunk_check_sum, 32)
        {
            return Err(LarkError::invalid(
                "chunk",
                "invalid upload ID, chunk index or chunk digest",
            ));
        }
        let mut fields = crate::req::FormDataBuilder::new()
            .field("upload_id", self.upload_id)
            .field("chunk_index", self.chunk_index.to_string())
            .field("chunk_check_sum", self.chunk_check_sum)
            .build();
        fields.extend(self.file.into_fields()?);
        Ok(fields)
    }
}
impl_resp_v2!(TypedCreateAppResp, CreateAppRespData, redacted);
impl_resp_v2!(
    TypedGetAppVisibilityAppResp,
    GetAppVisibilityAppRespData,
    redacted
);
impl_resp_v2!(TypedIconAppResp, IconAppRespData, redacted);
impl_resp_v2!(TypedPatchAppResp, PatchAppRespData, redacted);
impl_resp_v2!(
    TypedUploadHtmlCodeAndReleaseAppResp,
    UploadHtmlCodeAndReleaseAppRespData,
    redacted
);
impl_resp_v2!(
    TypedGetEnumDetailAppEnumResp,
    GetEnumDetailAppEnumRespData,
    redacted
);

/// Query parameters for `app_enum.get_enum_list_typed`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct GetEnumListAppEnumQuery {
    /// Page size.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
    /// Env.
    pub env: Option<String>,
}
redacted_debug!(GetEnumListAppEnumQuery);
impl_resp_v2!(
    TypedGetEnumListAppEnumResp,
    GetEnumListAppEnumRespData,
    redacted
);
impl_resp_v2!(
    TypedUploadAppStorageResp,
    UploadAppStorageRespData,
    redacted
);
impl_resp_v2!(
    TypedUploadCompleteAppStorageResp,
    UploadCompleteAppStorageRespData,
    redacted
);
impl_resp_v2!(
    TypedUploadInitializeAppStorageResp,
    UploadInitializeAppStorageRespData,
    redacted
);

/// Query parameters for `app_table.batch_update_table_records_typed`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct BatchUpdateTableRecordsAppTableQuery {
    /// Env.
    pub env: Option<String>,
    /// User identifier type.
    pub user_identifier_type: Option<String>,
}
redacted_debug!(BatchUpdateTableRecordsAppTableQuery);
impl_resp_v2!(
    TypedBatchUpdateTableRecordsAppTableResp,
    BatchUpdateTableRecordsAppTableRespData,
    redacted
);

/// Query parameters for `app_table.delete_table_records_typed`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct DeleteTableRecordsAppTableQuery {
    /// PostgREST filter expression, such as `age=gt.10`.
    pub filter: Option<String>,
    /// Env.
    pub env: Option<String>,
}
redacted_debug!(DeleteTableRecordsAppTableQuery);

/// Query parameters for `app_table.get_table_record_list_typed`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct GetTableRecordListAppTableQuery {
    /// Maximum 500 results per page. Defaults to 10.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
    /// Select.
    pub select: Option<String>,
    /// PostgREST filter expression, such as `age=gt.10`.
    pub filter: Option<String>,
    /// Order.
    pub order: Option<String>,
    /// Env.
    pub env: Option<String>,
    /// User identifier type.
    pub user_identifier_type: Option<String>,
}
redacted_debug!(GetTableRecordListAppTableQuery);
impl_resp_v2!(
    TypedGetTableRecordListAppTableResp,
    GetTableRecordListAppTableRespData,
    redacted
);

/// Query parameters for `app_table.patch_table_records_typed`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct PatchTableRecordsAppTableQuery {
    /// PostgREST filter expression, such as `age=gt.10`.
    pub filter: Option<String>,
    /// Env.
    pub env: Option<String>,
    /// User identifier type.
    pub user_identifier_type: Option<String>,
}
redacted_debug!(PatchTableRecordsAppTableQuery);
impl_resp_v2!(
    TypedPatchTableRecordsAppTableResp,
    PatchTableRecordsAppTableRespData,
    redacted
);

/// Query parameters for `app_table.post_table_records_typed`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct PostTableRecordsAppTableQuery {
    /// Columns.
    pub columns: Option<String>,
    /// On conflict.
    pub on_conflict: Option<String>,
    /// Env.
    pub env: Option<String>,
    /// User identifier type.
    pub user_identifier_type: Option<String>,
}
redacted_debug!(PostTableRecordsAppTableQuery);
impl_resp_v2!(
    TypedPostTableRecordsAppTableResp,
    PostTableRecordsAppTableRespData,
    redacted
);

/// Query parameters for `app_view.get_view_record_list_typed`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct GetViewRecordListAppViewQuery {
    /// Maximum 500 results per page. Defaults to 10.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
    /// Select.
    pub select: Option<String>,
    /// PostgREST filter expression, such as `age=gt.10`.
    pub filter: Option<String>,
    /// Order.
    pub order: Option<String>,
    /// Env.
    pub env: Option<String>,
    /// User identifier type.
    pub user_identifier_type: Option<String>,
}
redacted_debug!(GetViewRecordListAppViewQuery);
impl_resp_v2!(
    TypedGetViewRecordListAppViewResp,
    GetViewRecordListAppViewRespData,
    redacted
);
impl_resp_v2!(
    TypedIdConvertDirectoryUserResp,
    IdConvertDirectoryUserRespData,
    redacted
);

impl AppResource<'_> {
    /// POST `/open-apis/spark/v1/apps`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn create_typed(
        &self,
        body: &CreateAppReqBody,
        option: &RequestOption,
    ) -> Result<TypedCreateAppResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_v2_response::<CreateAppRespData, TypedCreateAppResp>()
        .await
    }

    /// GET `/open-apis/spark/v1/apps/:app_id/access-scope`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get_app_visibility_typed(
        &self,
        app_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<TypedGetAppVisibilityAppResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/access-scope",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .query("user_id_type", user_id_type)
        .retry_same_request()
        .send_v2_response::<GetAppVisibilityAppRespData, TypedGetAppVisibilityAppResp>()
        .await
    }

    /// POST `/open-apis/spark/v1/icon`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn icon_typed(
        &self,
        body: SparkUploadFile,
        option: &RequestOption,
    ) -> Result<TypedIconAppResp, LarkError> {
        validate_user_json(self.config, option)?;
        let fields = body.into_fields()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/icon",
            vec![AccessTokenType::User],
            option,
        )
        .without_replay()
        .form_body(fields)
        .file_upload()
        .send_v2_response::<IconAppRespData, TypedIconAppResp>()
        .await
    }

    /// PATCH `/open-apis/spark/v1/apps/:app_id`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn patch_typed(
        &self,
        app_id: &str,
        body: &PatchAppReqBody,
        option: &RequestOption,
    ) -> Result<TypedPatchAppResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_user_json(self.config, option)?;
        if body
            .name
            .as_deref()
            .is_some_and(|name| name.chars().count() > 64)
            || body
                .description
                .as_deref()
                .is_some_and(|description| description.chars().count() > 200)
        {
            return Err(LarkError::out_of_range(
                "app",
                "app name or description exceeds 64 or 200 characters respectively",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/spark/v1/apps/:app_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<PatchAppRespData, TypedPatchAppResp>()
        .await
    }

    /// PUT `/open-apis/spark/v1/apps/:app_id/access-scope`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn update_app_visibility_typed(
        &self,
        app_id: &str,
        user_id_type: Option<&str>,
        body: &UpdateAppVisibilityAppReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/spark/v1/apps/:app_id/access-scope",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_empty()
        .await
    }

    /// POST `/open-apis/spark/v1/apps/:app_id/upload_and_release_html_code`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn upload_html_code_and_release_typed(
        &self,
        app_id: &str,
        body: SparkUploadFile,
        option: &RequestOption,
    ) -> Result<TypedUploadHtmlCodeAndReleaseAppResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_user_json(self.config, option)?;
        let fields = body.into_fields()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/upload_and_release_html_code",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .without_replay()
        .form_body(fields)
        .file_upload()
        .send_v2_response::<UploadHtmlCodeAndReleaseAppRespData, _>()
        .await
    }
}

impl AppEnumResource<'_> {
    /// GET `/open-apis/spark/v1/apps/:app_id/enums/:enum_name`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get_enum_detail_typed(
        &self,
        app_id: &str,
        enum_name: &str,
        env: Option<&str>,
        option: &RequestOption,
    ) -> Result<TypedGetEnumDetailAppEnumResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_path_id("enum_name", enum_name)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/enums/:enum_name",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .path_param("enum_name", enum_name)
        .query("env", env)
        .retry_same_request()
        .send_v2_response::<GetEnumDetailAppEnumRespData, TypedGetEnumDetailAppEnumResp>()
        .await
    }

    /// GET `/open-apis/spark/v1/apps/:app_id/enums`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get_enum_list_typed(
        &self,
        app_id: &str,
        query: &GetEnumListAppEnumQuery,
        option: &RequestOption,
    ) -> Result<TypedGetEnumListAppEnumResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/enums",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .query("env", query.env.as_deref())
        .retry_same_request()
        .send_v2_response::<GetEnumListAppEnumRespData, TypedGetEnumListAppEnumResp>()
        .await
    }
}

impl AppStorageResource<'_> {
    /// POST `/open-apis/spark/v1/apps/:app_id/storage/upload`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn upload_typed(
        &self,
        app_id: &str,
        body: UploadAppStorageReqBody,
        option: &RequestOption,
    ) -> Result<TypedUploadAppStorageResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_user_json(self.config, option)?;
        let fields = body.into_fields()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/storage/upload",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .without_replay()
        .form_body(fields)
        .file_upload()
        .send_v2_response::<UploadAppStorageRespData, TypedUploadAppStorageResp>()
        .await
    }

    /// POST `/open-apis/spark/v1/apps/:app_id/storage/upload/complete`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn upload_complete_typed(
        &self,
        app_id: &str,
        body: &UploadCompleteAppStorageReqBody,
        option: &RequestOption,
    ) -> Result<TypedUploadCompleteAppStorageResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/storage/upload/complete",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<UploadCompleteAppStorageRespData, TypedUploadCompleteAppStorageResp>()
        .await
    }

    /// POST `/open-apis/spark/v1/apps/:app_id/storage/upload/initialize`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn upload_initialize_typed(
        &self,
        app_id: &str,
        body: &UploadInitializeAppStorageReqBody,
        option: &RequestOption,
    ) -> Result<TypedUploadInitializeAppStorageResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/storage/upload/initialize",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<UploadInitializeAppStorageRespData, _>()
        .await
    }

    /// POST `/open-apis/spark/v1/apps/:app_id/storage/upload/part`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn upload_part_typed(
        &self,
        app_id: &str,
        body: UploadPartAppStorageReqBody,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_user_json(self.config, option)?;
        let fields = body.into_fields()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/storage/upload/part",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .without_replay()
        .form_body(fields)
        .file_upload()
        .send_empty()
        .await
    }
}

// Validate the array without rewriting the caller's JSON string or
// interpreting application-defined field values.
fn validate_records(records: Option<&str>) -> Result<(), LarkError> {
    let rows =
        serde_json::from_str::<Vec<std::collections::BTreeMap<String, serde::de::IgnoredAny>>>(
            records.unwrap_or_default(),
        )
        .map_err(|_| LarkError::invalid("records", "records must be a JSON array of objects"))?;
    if rows.len() > 500 {
        return Err(LarkError::out_of_range(
            "records",
            "records exceeds 500 rows",
        ));
    }
    Ok(())
}

impl AppTableResource<'_> {
    /// PATCH `/open-apis/spark/v1/apps/:app_id/tables/:table_name/records_batch_update`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn batch_update_table_records_typed(
        &self,
        app_id: &str,
        table_name: &str,
        query: &BatchUpdateTableRecordsAppTableQuery,
        body: &BatchUpdateTableRecordsAppTableReqBody,
        option: &RequestOption,
    ) -> Result<TypedBatchUpdateTableRecordsAppTableResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_path_id("table_name", table_name)?;
        validate_user_json(self.config, option)?;
        validate_records(body.records.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/spark/v1/apps/:app_id/tables/:table_name/records_batch_update",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .path_param("table_name", table_name)
        .query("env", query.env.as_deref())
        .query(
            "user_identifier_type",
            query.user_identifier_type.as_deref(),
        )
        .without_replay()
        .json_body(body)?
        .send_v2_response::<BatchUpdateTableRecordsAppTableRespData, _>()
        .await
    }

    /// DELETE `/open-apis/spark/v1/apps/:app_id/tables/:table_name/records`. Requires a user token.
    /// Sends once without retries or redirects.
    /// Supply a nonblank filter to select the records to delete.
    pub async fn delete_table_records_typed(
        &self,
        app_id: &str,
        table_name: &str,
        query: &DeleteTableRecordsAppTableQuery,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_path_id("table_name", table_name)?;
        validate_user_json(self.config, option)?;
        if query.filter.as_deref().is_none_or(|s| s.trim().is_empty()) {
            return Err(LarkError::missing(
                "filter",
                "a record deletion filter is required",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/spark/v1/apps/:app_id/tables/:table_name/records",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .path_param("table_name", table_name)
        .query("filter", query.filter.as_deref())
        .query("env", query.env.as_deref())
        .without_replay()
        .send_empty()
        .await
    }

    /// GET `/open-apis/spark/v1/apps/:app_id/tables/:table_name/records`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get_table_record_list_typed(
        &self,
        app_id: &str,
        table_name: &str,
        query: &GetTableRecordListAppTableQuery,
        option: &RequestOption,
    ) -> Result<TypedGetTableRecordListAppTableResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_path_id("table_name", table_name)?;
        validate_user_json(self.config, option)?;
        if query
            .page_size
            .is_some_and(|size| !(1..=500).contains(&size))
        {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 500",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/tables/:table_name/records",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .path_param("table_name", table_name)
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .query("select", query.select.as_deref())
        .query("filter", query.filter.as_deref())
        .query("order", query.order.as_deref())
        .query("env", query.env.as_deref())
        .query(
            "user_identifier_type",
            query.user_identifier_type.as_deref(),
        )
        .retry_same_request()
        .send_v2_response::<GetTableRecordListAppTableRespData, _>()
        .await
    }

    /// PATCH `/open-apis/spark/v1/apps/:app_id/tables/:table_name/records`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn patch_table_records_typed(
        &self,
        app_id: &str,
        table_name: &str,
        query: &PatchTableRecordsAppTableQuery,
        body: &PatchTableRecordsAppTableReqBody,
        option: &RequestOption,
    ) -> Result<TypedPatchTableRecordsAppTableResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_path_id("table_name", table_name)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/spark/v1/apps/:app_id/tables/:table_name/records",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .path_param("table_name", table_name)
        .query("filter", query.filter.as_deref())
        .query("env", query.env.as_deref())
        .query(
            "user_identifier_type",
            query.user_identifier_type.as_deref(),
        )
        .without_replay()
        .json_body(body)?
        .send_v2_response::<PatchTableRecordsAppTableRespData, TypedPatchTableRecordsAppTableResp>()
        .await
    }

    /// POST `/open-apis/spark/v1/apps/:app_id/tables/:table_name/records`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn post_table_records_typed(
        &self,
        app_id: &str,
        table_name: &str,
        query: &PostTableRecordsAppTableQuery,
        body: &PostTableRecordsAppTableReqBody,
        option: &RequestOption,
    ) -> Result<TypedPostTableRecordsAppTableResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_path_id("table_name", table_name)?;
        validate_user_json(self.config, option)?;
        validate_records(body.records.as_deref())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/apps/:app_id/tables/:table_name/records",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .path_param("table_name", table_name)
        .query("columns", query.columns.as_deref())
        .query("on_conflict", query.on_conflict.as_deref())
        .query("env", query.env.as_deref())
        .query(
            "user_identifier_type",
            query.user_identifier_type.as_deref(),
        )
        .without_replay()
        .json_body(body)?
        .send_v2_response::<PostTableRecordsAppTableRespData, TypedPostTableRecordsAppTableResp>()
        .await
    }
}

impl AppViewResource<'_> {
    /// GET `/open-apis/spark/v1/apps/:app_id/views/:view_name/records`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get_view_record_list_typed(
        &self,
        app_id: &str,
        view_name: &str,
        query: &GetViewRecordListAppViewQuery,
        option: &RequestOption,
    ) -> Result<TypedGetViewRecordListAppViewResp, LarkError> {
        validate_path_id("app_id", app_id)?;
        validate_path_id("view_name", view_name)?;
        validate_user_json(self.config, option)?;
        if query
            .page_size
            .is_some_and(|size| !(1..=500).contains(&size))
        {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 500",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/spark/v1/apps/:app_id/views/:view_name/records",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("app_id", app_id)
        .path_param("view_name", view_name)
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .query("select", query.select.as_deref())
        .query("filter", query.filter.as_deref())
        .query("order", query.order.as_deref())
        .query("env", query.env.as_deref())
        .query(
            "user_identifier_type",
            query.user_identifier_type.as_deref(),
        )
        .retry_same_request()
        .send_v2_response::<GetViewRecordListAppViewRespData, TypedGetViewRecordListAppViewResp>()
        .await
    }
}

impl DirectoryUserResource<'_> {
    /// POST `/open-apis/spark/v1/directory/user/id_convert`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn id_convert_typed(
        &self,
        body: &IdConvertDirectoryUserReqBody,
        option: &RequestOption,
    ) -> Result<TypedIdConvertDirectoryUserResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        if body.ids.as_ref().is_some_and(|ids| ids.len() > 100) {
            return Err(LarkError::out_of_range("ids", "ids exceeds 100 entries"));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/spark/v1/directory/user/id_convert",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .without_replay()
        .json_body(body)?
        .send_v2_response::<IdConvertDirectoryUserRespData, TypedIdConvertDirectoryUserResp>()
        .await
    }
}
