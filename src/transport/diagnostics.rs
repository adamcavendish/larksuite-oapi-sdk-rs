//! Response diagnostics for endpoints whose payloads may contain sensitive data.

mod service_operations;

use crate::config::Config;
use crate::constants;
use crate::error::LarkError;
use crate::req::ApiReq;
use crate::resp::{ApiResp, CodeError, CodeErrorInfo};

pub(super) const AGENT_STREAM: &str = "/open-apis/agent/v1/sessions/:session_id/events/:message_id";

pub(super) const MAIL_AUTO_REPLY: &str =
    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/settings/auto_reply";

pub(super) const MAIL_MESSAGE_MODIFY: &str =
    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/modify";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SensitiveResource {
    /// Typed service requests that can carry private records, credentials or identifiers.
    PrivateOperation(&'static str),
    Messaging(super::messaging::Route),
    /// Token exchanges keep their own transport policy.
    Credential(&'static str),
    Agent(&'static str),
    Coworker(&'static str),
    ApprovalInitiation,
    CalendarSearch,
    CalendarEvent(&'static str),
    CalendarShare,
    CalendarFreeBusy(&'static str),
    ContactUserSearch,
    ImChatMemberList,
    ImRead(&'static str),
    ImFeed(&'static str),
    OkrComment(&'static str),
    UserProfiles,
    DriveTitle,
    DriveRootFolder,
    WikiMoveToDrive,
    WikiWrite(&'static str),
    WikiTask,
    DrivePreview(&'static str),
    DriveHistory,
    DriveDownload,
    DriveVersionWrite(&'static str),
    DriveComment,
    DriveQuota,
    DrivePermissionApply,
    DriveSecureLabel(&'static str),
    MindnoteNodes,
    MinutesUpload,
    MinutesSearch,
    AdminAiUsage,
    MinutesArtifacts,
    MinutesTranscript,
    MinutesSpeakers,
    VcExport,
    VcRead(&'static str),
    AcsAccessPhoto,
    AcsUserFace,
    CorehrFile,
    CorehrSignatureFile,
    CorehrRead(&'static str),
    CorehrWrite(&'static str),
    MinutesPermissionApply,
    MinutesRead(&'static str),
    MinutesEdit(&'static str),
    WhiteboardExport,
    TaskAgent,
    MailRead(&'static str),
    MailWrite(&'static str),
    AttendanceReportDelete,
    BotMenu,
    AttendanceStats(&'static str),
    AttendanceTasks,
    TaskRead(&'static str),
    VcMeetingControl(&'static str),
    VcBotControl(&'static str),
    BaseSchema(&'static str),
    BaseRecords(&'static str),
    Collaborator,
    AutomationTriggerList,
    AutomationTrigger,
    AutomationWebhook(&'static str),
    OpenApiKeyList,
    OpenApiKey,
    OpenApiKeyRefresh,
    SqlCommands,
    DdlChanges,
    SparkCache,
    SparkCacheClear,
    SparkDbDevInit,
    SparkDbRecovery,
    SparkDbRecoveryDiff,
    SparkDbRecoveryApply,
    SparkAppExport,
    SparkTableExport,
    SparkTableImport,
    SparkRoleList,
    SparkRoleDetail,
    SparkRoleMembers,
    SparkRoleAdd,
    SparkRoleRemove,
    SparkUserRoles,
    SparkEnvVarList,
    SparkEnvVarSet,
    SparkEnvVarDelete,
    SparkLogs,
    SparkTraceSearch,
    SparkTrace,
    SparkStackTrace,
    SparkMetrics,
    SparkAnalytics,
    SparkOverview,
    SparkCreditUsage,
    SparkAvailableScope,
    SparkReleaseUpdate,
    #[cfg(feature = "ws")]
    WsBootstrap,
    #[cfg(feature = "ws")]
    WsTenantToken,
    #[cfg(feature = "ws")]
    WsUserBinding,
}

// A raw reference can itself be named "open-apis". Locate the entire Base
// prefix before interpreting individual table, field or view names.
fn base_resource(path: &str, method: &http::Method) -> Option<SensitiveResource> {
    if method == http::Method::POST
        && path
            .trim_end_matches('/')
            .ends_with("/open-apis/base/v3/bases")
    {
        return Some(SensitiveResource::BaseSchema("/open-apis/base/v3/bases"));
    }
    if method == http::Method::GET
        && let Some((_, "meta")) = path
            .trim_end_matches('/')
            .rsplit_once("/open-apis/base/v3/record_share/")
            .and_then(|(_, tail)| tail.split_once('/'))
    {
        return Some(SensitiveResource::BaseRecords(
            "/open-apis/base/v3/record_share/:record_share_token/meta",
        ));
    }
    let (_, tail) = path.rsplit_once("/open-apis/base/v3/bases/")?;
    let tail = tail.trim_end_matches('/');
    if method == http::Method::POST {
        match tail {
            "tables/forms/detail" => {
                return Some(SensitiveResource::BaseRecords(
                    "/open-apis/base/v3/bases/tables/forms/detail",
                ));
            }
            "tables/forms/submit" => {
                return Some(SensitiveResource::BaseRecords(
                    "/open-apis/base/v3/bases/tables/forms/submit",
                ));
            }
            _ => {}
        }
    }
    if let Some((_, action)) = tail.split_once('/') {
        let role = match (method, action) {
            (&http::Method::PUT, "advperm/enable") => {
                Some("/open-apis/base/v3/bases/:base_token/advperm/enable")
            }
            (&http::Method::GET | &http::Method::POST, "roles") => {
                Some("/open-apis/base/v3/bases/:base_token/roles")
            }
            (&http::Method::GET | &http::Method::PUT | &http::Method::DELETE, _)
                if action
                    .strip_prefix("roles/")
                    .is_some_and(|id| !id.contains('/')) =>
            {
                Some("/open-apis/base/v3/bases/:base_token/roles/:role_id")
            }
            _ => None,
        };
        if let Some(template) = role {
            return Some(SensitiveResource::BaseSchema(template));
        }
    }
    if method == http::Method::GET {
        if tail
            .split_once('/')
            .is_some_and(|(_, rest)| rest == "record_history")
        {
            return Some(SensitiveResource::BaseRecords(
                "/open-apis/base/v3/bases/:base_token/record_history",
            ));
        }
        return base_schema_template(tail).map(SensitiveResource::BaseSchema);
    }

    let mut segments = tail.split('/');
    let _base = segments.next()?;
    match segments.next()? {
        "copy" if method == http::Method::POST && segments.next().is_none() => {
            return Some(SensitiveResource::BaseSchema(
                "/open-apis/base/v3/bases/:base_token/copy",
            ));
        }
        "blocks" => {
            let template = match (method, segments.next(), segments.next(), segments.next()) {
                (&http::Method::POST, None, None, None) => {
                    "/open-apis/base/v3/bases/:base_token/blocks"
                }
                (&http::Method::POST, Some("list"), None, None) => {
                    "/open-apis/base/v3/bases/:base_token/blocks/list"
                }
                (&http::Method::POST, Some(_), Some("move"), None) => {
                    "/open-apis/base/v3/bases/:base_token/blocks/:block_id/move"
                }
                (&http::Method::POST, Some(_), Some("rename"), None) => {
                    "/open-apis/base/v3/bases/:base_token/blocks/:block_id/rename"
                }
                (&http::Method::DELETE, Some(_), None, None) => {
                    "/open-apis/base/v3/bases/:base_token/blocks/:block_id"
                }
                _ => return None,
            };
            return Some(SensitiveResource::BaseSchema(template));
        }
        "copy_table_state" if method == http::Method::POST && segments.next().is_none() => {
            return Some(SensitiveResource::BaseSchema(
                "/open-apis/base/v3/bases/:base_token/copy_table_state",
            ));
        }
        "tables" => {}
        _ => return None,
    }
    // Writes share the read templates, but each resource accepts different
    // methods. Keep adjacent routes such as field extensions separate.
    let schema = || base_schema_template(tail).map(SensitiveResource::BaseSchema);
    match (segments.next(), segments.next()) {
        (None, None) if method == http::Method::POST => return schema(),
        (Some(_), None) if matches!(*method, http::Method::PATCH | http::Method::DELETE) => {
            return schema();
        }
        (Some(_), Some("copy")) if method == http::Method::POST && segments.next().is_none() => {
            return Some(SensitiveResource::BaseSchema(
                "/open-apis/base/v3/bases/:base_token/tables/:table_id/copy",
            ));
        }
        (Some(_), Some(collection @ ("fields" | "views"))) => {
            return match (collection, method, segments.next(), segments.next()) {
                (_, &http::Method::POST, None, None)
                | (_, &http::Method::DELETE, Some(_), None)
                | ("fields", &http::Method::PUT, Some(_), None | Some("button_rule"))
                | ("views", &http::Method::PATCH, Some(_), None)
                | ("views", &http::Method::PUT, Some(_), Some(_)) => schema(),
                _ => None,
            };
        }
        (Some(_), Some("records")) => {}
        (Some(_), Some(action)) if method == http::Method::POST && segments.next().is_none() => {
            let template = match action {
                "get_attachments" => {
                    "/open-apis/base/v3/bases/:base_token/tables/:table_id/get_attachments"
                }
                "append_attachments" => {
                    "/open-apis/base/v3/bases/:base_token/tables/:table_id/append_attachments"
                }
                "remove_attachments" => {
                    "/open-apis/base/v3/bases/:base_token/tables/:table_id/remove_attachments"
                }
                _ => return None,
            };
            return Some(SensitiveResource::BaseRecords(template));
        }
        _ => return None,
    }
    // Only match the new record operations. Search and share links have
    // their own error contracts, even though they also use POST.
    macro_rules! record_path {
        ($suffix:literal) => {
            concat!(
                "/open-apis/base/v3/bases/:base_token/tables/:table_id/records",
                $suffix
            )
        };
    }
    let template = match (method, segments.next(), segments.next()) {
        (&http::Method::POST, None, None) => record_path!(""),
        (&http::Method::PATCH, Some(_), None) => record_path!("/:record_id"),
        (&http::Method::POST, Some("batch_get"), None) => record_path!("/batch_get"),
        (&http::Method::POST, Some("batch_create"), None) => record_path!("/batch_create"),
        (&http::Method::POST, Some("batch_update"), None) => record_path!("/batch_update"),
        (&http::Method::POST, Some("batch_delete"), None) => record_path!("/batch_delete"),
        _ => return None,
    };
    Some(SensitiveResource::BaseRecords(template))
}

fn base_schema_template(tail: &str) -> Option<&'static str> {
    let mut segments = tail.split('/');
    match (segments.next()?, segments.next()) {
        ("" | "templates", None) => return None,
        (_, None) => return Some("/open-apis/base/v3/bases/:base_token"),
        (_, Some("tables")) => {}
        _ => return None,
    }
    if segments.next().is_none() {
        return Some("/open-apis/base/v3/bases/:base_token/tables");
    }

    macro_rules! table_path {
        ($suffix:literal) => {
            concat!(
                "/open-apis/base/v3/bases/:base_token/tables/:table_id",
                $suffix
            )
        };
    }

    let Some(collection) = segments.next() else {
        return Some(table_path!(""));
    };

    // Each collection has a list, a single item and a fixed set of settings.
    // Keep adjacent APIs such as visible_fields and field_extensions separate.
    macro_rules! collection_paths {
        ($list:literal, $item:literal, $($setting:literal),+) => {
            match (segments.next(), segments.next(), segments.next()) {
                (None, None, None) => Some(table_path!($list)),
                (Some(_), None, None) => Some(concat!(table_path!($list), $item)),
                $(
                    (Some(_), Some($setting), None) => {
                        Some(concat!(table_path!($list), $item, "/", $setting))
                    }
                )+
                _ => None,
            }
        };
    }
    match collection {
        "fields" => collection_paths!("/fields", "/:field_id", "options", "button_rule"),
        "views" => collection_paths!(
            "/views",
            "/:view_id",
            "filter",
            "sort",
            "group",
            "timebar",
            "card"
        ),
        _ => None,
    }
}

pub(super) fn matches_template(path: &str, template: &str) -> bool {
    let mut segments = path.split('/');
    for part in template.split('/') {
        let Some(value) = segments.next() else {
            return false;
        };
        if (value.is_empty() && !part.is_empty()) || (!part.starts_with(':') && value != part) {
            return false;
        }
    }
    segments.next().is_none()
}

fn credential_template(path: &str) -> Option<&'static str> {
    let path = path.trim_end_matches('/');
    [
        constants::OAUTH_TOKEN_URL_PATH,
        constants::USER_OAUTH_TOKEN_URL_PATH,
        constants::DEVICE_AUTHORIZATION_URL_PATH,
        constants::TOKEN_REVOCATION_URL_PATH,
        constants::APP_ACCESS_TOKEN_INTERNAL_URL_PATH,
        constants::APP_ACCESS_TOKEN_URL_PATH,
        constants::TENANT_ACCESS_TOKEN_INTERNAL_URL_PATH,
        constants::TENANT_ACCESS_TOKEN_URL_PATH,
        constants::APPLY_APP_TICKET_PATH,
        "/open-apis/authen/v1/access_token",
        "/open-apis/authen/v1/refresh_access_token",
        "/open-apis/authen/v1/oidc/access_token",
        "/open-apis/authen/v1/oidc/refresh_access_token",
    ]
    .into_iter()
    .find(|template| path.ends_with(template))
}

impl SensitiveResource {
    pub(super) const MINUTES_CLIP: Self =
        Self::MinutesEdit("/open-apis/minutes/v1/minutes/:minute_token/clip");
    pub(crate) const COWORKER_STREAM: Self =
        Self::Coworker("/open-apis/coworker/v1/sessions/:session_id/messages/:message_id/stream");
    pub(crate) const AGENT_EVENTS: Self = Self::Agent(AGENT_STREAM);

    pub(crate) const VC_SET_HOST: Self =
        Self::VcMeetingControl("/open-apis/vc/v1/meetings/:meeting_id/set_host");

    /// Raw and compatibility calls can reach the same routes as typed resources.
    pub(super) fn for_request(config: &Config, req: &ApiReq) -> Option<Self> {
        let classify = |path: &str| Self::from_path(path, &req.http_method);
        // Ordinary SDK route templates need neither substitution nor URL normalization.
        if req.api_path.starts_with("/open-apis/")
            && req.path_params.0.is_empty()
            && req
                .api_path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b':' | b'_' | b'-'))
        {
            return classify(&req.api_path);
        }

        // Classify the complete logical URL before tracing or gateway rewrites.
        // URL parsing resolves dot segments, including percent-encoded ones.
        let logical = super::build_url(config, req);
        crate::url_resolver::sanitized_url(&logical)
            .and_then(|url| classify(url.path()))
            .or_else(|| classify(&req.api_path))
            .or_else(|| classify(&logical))
    }

    pub(super) fn from_path(path: &str, method: &http::Method) -> Option<Self> {
        let path = path.split(['?', '#']).next()?;
        if let Some(route) = super::messaging::Route::find(path, method) {
            return Some(Self::Messaging(route));
        }
        if let Some(template) = credential_template(path) {
            return Some(Self::Credential(template));
        }
        if let Some(template) = service_operations::template(path, method) {
            return Some(Self::PrivateOperation(template));
        }
        if let Some((_, tail)) = path
            .trim_end_matches('/')
            .rsplit_once("/open-apis/agent/v1/")
        {
            if tail == "files" && method == http::Method::POST {
                return Some(Self::Agent("/open-apis/agent/v1/files"));
            }
            let mut parts = tail.split('/');
            if parts.next() == Some("sessions") {
                let session = parts.next();
                let resource = parts.next();
                let message = parts.next();
                let template = match (method, session, resource, message, parts.next()) {
                    (&http::Method::GET | &http::Method::POST, None, None, None, None) => {
                        "/open-apis/agent/v1/sessions"
                    }
                    (
                        &http::Method::GET | &http::Method::PATCH | &http::Method::DELETE,
                        Some(id),
                        None,
                        None,
                        None,
                    ) if !id.is_empty() => "/open-apis/agent/v1/sessions/:session_id",
                    (&http::Method::GET, Some(id), Some("messages"), None, None)
                        if !id.is_empty() =>
                    {
                        "/open-apis/agent/v1/sessions/:session_id/messages"
                    }
                    (&http::Method::POST, Some(_), Some("events"), None, None) => {
                        "/open-apis/agent/v1/sessions/:session_id/events"
                    }
                    (&http::Method::GET, Some(_), Some("events"), Some(_), None) => AGENT_STREAM,
                    (&http::Method::GET, Some(_), Some("messages"), Some(_), None) => {
                        "/open-apis/agent/v1/sessions/:session_id/messages/:message_id"
                    }
                    _ => return None,
                };
                return Some(Self::Agent(template));
            }
        }
        if let Some((_, tail)) = path
            .trim_end_matches('/')
            .rsplit_once("/open-apis/coworker/v1/")
        {
            let mut parts = tail.split('/');
            let root = parts.next()?;
            let _id = parts.next().filter(|id| !id.is_empty())?;
            let child = parts.next()?;
            let template = match (method, root, child, parts.next()) {
                (&http::Method::GET | &http::Method::POST, "agent_employees", "sessions", None) => {
                    "/open-apis/coworker/v1/agent_employees/:agent_employee_id/sessions"
                }
                (&http::Method::GET | &http::Method::POST, "sessions", "messages", None) => {
                    "/open-apis/coworker/v1/sessions/:session_id/messages"
                }
                (&http::Method::GET, "sessions", "messages", Some(id)) if !id.is_empty() => {
                    match (parts.next(), parts.next()) {
                        (None, None) => {
                            "/open-apis/coworker/v1/sessions/:session_id/messages/:message_id"
                        }
                        (Some("events"), None) => {
                            "/open-apis/coworker/v1/sessions/:session_id/messages/:message_id/events"
                        }
                        (Some("stream"), None) => return Some(Self::COWORKER_STREAM),
                        _ => return None,
                    }
                }
                _ => return None,
            };
            return Some(Self::Coworker(template));
        }
        if let Some(resource) = base_resource(path, method) {
            return Some(resource);
        }
        if let Some((_, tail)) = path.trim_end_matches('/').rsplit_once("/open-apis/okr/v2/") {
            let mut segments = tail.split('/');
            if segments.next() == Some("comments") {
                let id = segments.next().filter(|id| !id.is_empty());
                let action = segments.next();
                let template = match (method, id, action, segments.next()) {
                    (&http::Method::GET | &http::Method::POST, None, None, None) => {
                        "/open-apis/okr/v2/comments"
                    }
                    (
                        &http::Method::GET | &http::Method::PATCH | &http::Method::DELETE,
                        Some(_),
                        None,
                        None,
                    ) => "/open-apis/okr/v2/comments/:comment_id",
                    (&http::Method::POST, Some(_), Some("solve"), None) => {
                        "/open-apis/okr/v2/comments/:comment_id/solve"
                    }
                    (&http::Method::POST, Some(_), Some("reopen"), None) => {
                        "/open-apis/okr/v2/comments/:comment_id/reopen"
                    }
                    _ => return None,
                };
                return Some(Self::OkrComment(template));
            }
        }
        if method == http::Method::GET
            && let Some((_, "members/list")) = path
                .trim_end_matches('/')
                .rsplit_once("/open-apis/im/v1/chats/")
                .and_then(|(_, tail)| tail.split_once('/'))
        {
            return Some(Self::ImChatMemberList);
        }
        // Match the full prefix before a whiteboard ID such as "open-apis".
        if method == http::Method::POST
            && let Some((_, "export")) = path
                .trim_end_matches('/')
                .rsplit_once("/open-apis/board/v1/whiteboards/")
                .and_then(|(_, tail)| tail.split_once('/'))
        {
            return Some(Self::WhiteboardExport);
        }
        if matches!(*method, http::Method::GET | http::Method::PUT)
            && path
                .trim_end_matches('/')
                .ends_with("/open-apis/spark/v1/available_scope")
        {
            return Some(Self::SparkAvailableScope);
        }
        if *method == http::Method::POST
            && path
                .trim_end_matches('/')
                .ends_with("/open-apis/spark/v1/apps/export")
        {
            return Some(Self::SparkAppExport);
        }
        if let Some((app, operation)) = path
            .trim_end_matches('/')
            .rsplit_once("/open-apis/spark/v1/apps/")
            .and_then(|(_, tail)| tail.split_once('/'))
            && !app.is_empty()
        {
            match (method, operation) {
                (&http::Method::GET | &http::Method::DELETE, "cache") => {
                    return Some(Self::SparkCache);
                }
                (&http::Method::GET, "analytics/overview") => return Some(Self::SparkOverview),
                (&http::Method::GET, "credit_usage") => return Some(Self::SparkCreditUsage),
                (&http::Method::PUT, path)
                    if path
                        .strip_prefix("releases/")
                        .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
                {
                    return Some(Self::SparkReleaseUpdate);
                }
                (&http::Method::POST, "cache/clear") => return Some(Self::SparkCacheClear),
                (&http::Method::POST, "db_dev_init") => return Some(Self::SparkDbDevInit),
                (&http::Method::POST, "db/env_recovery") => return Some(Self::SparkDbRecovery),
                (&http::Method::GET, "db/env_recovery_diff_status") => {
                    return Some(Self::SparkDbRecoveryDiff);
                }
                (&http::Method::GET, "db/env_recovery_apply_status") => {
                    return Some(Self::SparkDbRecoveryApply);
                }
                (&http::Method::GET, "db/data_export") => return Some(Self::SparkTableExport),
                (&http::Method::POST, "db/data_import") => return Some(Self::SparkTableImport),
                _ => {}
            }
            if operation == "triggers" {
                return Some(Self::AutomationTriggerList);
            }
            if let Some(item) = operation.strip_prefix("triggers/") {
                return Some(match item.split_once('/').map(|(_, action)| action) {
                    Some("webhook/token/status") => Self::AutomationWebhook(
                        "/open-apis/spark/v1/apps/:app_id/triggers/:name/webhook/token/status",
                    ),
                    Some("webhook/token/reset") => Self::AutomationWebhook(
                        "/open-apis/spark/v1/apps/:app_id/triggers/:name/webhook/token/reset",
                    ),
                    Some("webhook/url/reset") => Self::AutomationWebhook(
                        "/open-apis/spark/v1/apps/:app_id/triggers/:name/webhook/url/reset",
                    ),
                    _ => Self::AutomationTrigger,
                });
            }
            // Match the complete Spark prefix first. An app or key ID can
            // itself be named "open-apis".
            if operation == "oapi_apikeys" {
                return Some(Self::OpenApiKeyList);
            }
            if let Some(item) = operation.strip_prefix("oapi_apikeys/") {
                return Some(if item.ends_with("/refresh") {
                    Self::OpenApiKeyRefresh
                } else {
                    Self::OpenApiKey
                });
            }
            let mut parts = operation.split('/');
            if parts.next() == Some("roles") {
                return match (method, parts.next(), parts.next(), parts.next()) {
                    (&http::Method::GET | &http::Method::POST, None, None, None) => {
                        Some(Self::SparkRoleList)
                    }
                    (
                        &http::Method::GET | &http::Method::PATCH | &http::Method::DELETE,
                        Some(id),
                        None,
                        None,
                    ) if !id.is_empty() => Some(Self::SparkRoleDetail),
                    (&http::Method::GET, Some(id), Some("member_list"), None) if !id.is_empty() => {
                        Some(Self::SparkRoleMembers)
                    }
                    (&http::Method::POST, Some(id), Some("member_add"), None) if !id.is_empty() => {
                        Some(Self::SparkRoleAdd)
                    }
                    (&http::Method::POST, Some(id), Some("member_remove"), None)
                        if !id.is_empty() =>
                    {
                        Some(Self::SparkRoleRemove)
                    }
                    _ => None,
                };
            }
        }
        if method == http::Method::POST
            && let Some((_, operation)) = path
                .trim_end_matches('/')
                .rsplit_once("/open-apis/spark/v1/apps/")
                .and_then(|(_, tail)| tail.split_once('/'))
        {
            match operation {
                "user_role_list" => return Some(Self::SparkUserRoles),
                "env_vars" => return Some(Self::SparkEnvVarList),
                "create_or_update_env_var" => return Some(Self::SparkEnvVarSet),
                "delete_env_vars" => return Some(Self::SparkEnvVarDelete),
                "search_logs" => return Some(Self::SparkLogs),
                "search_traces" => return Some(Self::SparkTraceSearch),
                "trace" => return Some(Self::SparkTrace),
                "resolve_stack_trace" => return Some(Self::SparkStackTrace),
                "query_metrics_data" => return Some(Self::SparkMetrics),
                "query_analytics_data" => return Some(Self::SparkAnalytics),
                _ => {}
            }
        }
        if let Some((_, action)) = path
            .trim_end_matches('/')
            .rsplit_once("/open-apis/drive/v1/medias/")
            .and_then(|(_, tail)| tail.split_once('/'))
        {
            match (method, action) {
                (&http::Method::POST, "preview_result") => {
                    return Some(Self::DrivePreview(
                        "/open-apis/drive/v1/medias/:file_token/preview_result",
                    ));
                }
                (&http::Method::GET, "preview_download") => {
                    return Some(Self::DrivePreview(
                        "/open-apis/drive/v1/medias/:file_token/preview_download",
                    ));
                }
                _ => {}
            }
        }
        if let Some((_, action)) = path
            .trim_end_matches('/')
            .rsplit_once("/open-apis/drive/v1/files/")
            .and_then(|(_, tail)| tail.split_once('/'))
        {
            match (method, action) {
                (&http::Method::GET, "history") => return Some(Self::DriveHistory),
                (&http::Method::GET, "download") => return Some(Self::DriveDownload),
                (&http::Method::POST, "revert") => {
                    return Some(Self::DriveVersionWrite(
                        "/open-apis/drive/v1/files/:file_token/revert",
                    ));
                }
                (&http::Method::POST, "version_del") => {
                    return Some(Self::DriveVersionWrite(
                        "/open-apis/drive/v1/files/:file_token/version_del",
                    ));
                }
                _ => {}
            }
        }
        if method == http::Method::POST
            && let Some((token, "members/apply")) = path
                .trim_end_matches('/')
                .rsplit_once("/open-apis/drive/v1/permissions/")
                .and_then(|(_, tail)| tail.split_once('/'))
            && !token.is_empty()
        {
            return Some(Self::DrivePermissionApply);
        }
        // A resource ID may itself be "open-apis". Match the full route prefix.
        let resource_path = path.trim_end_matches('/');
        if let Some((calendar_id, tail)) = resource_path
            .rsplit_once("/open-apis/calendar/v4/calendars/")
            .and_then(|(_, tail)| tail.split_once('/'))
            && !calendar_id.is_empty()
        {
            if let Some((event_id, action)) = tail
                .strip_prefix("events/")
                .and_then(|rest| rest.split_once('/'))
                && !event_id.is_empty()
            {
                let route = match (method, action) {
                    (&http::Method::POST, "reply") => {
                        Some("/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/reply")
                    }
                    (&http::Method::GET, "instances") => Some(
                        "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/instances",
                    ),
                    (&http::Method::GET | &http::Method::POST, "attendees") => Some(
                        "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/attendees",
                    ),
                    (&http::Method::POST, "attendees/batch_delete") => Some(
                        "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/attendees/batch_delete",
                    ),
                    (&http::Method::GET, path)
                        if path
                            .strip_prefix("attendees/")
                            .and_then(|rest| rest.strip_suffix("/chat_members"))
                            .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
                    {
                        Some(
                            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/attendees/:attendee_id/chat_members",
                        )
                    }
                    _ => None,
                };
                if let Some(route) = route {
                    return Some(Self::CalendarEvent(route));
                }
            }
            let template = match (method, tail) {
                (&http::Method::GET | &http::Method::POST, "events") => {
                    Some("/open-apis/calendar/v4/calendars/:calendar_id/events")
                }
                (&http::Method::POST, "events/mget_instance_relation_info") => Some(
                    "/open-apis/calendar/v4/calendars/:calendar_id/events/mget_instance_relation_info",
                ),
                (&http::Method::GET, "events/instance_view") => {
                    Some("/open-apis/calendar/v4/calendars/:calendar_id/events/instance_view")
                }
                (&http::Method::GET | &http::Method::PATCH | &http::Method::DELETE, path)
                    if path
                        .strip_prefix("events/")
                        .is_some_and(|id| !id.contains('/')) =>
                {
                    Some("/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id")
                }
                _ => None,
            };
            if let Some(template) = template {
                return Some(Self::CalendarEvent(template));
            }
        }
        let matches_id = |prefix: &str, action: &str| {
            resource_path
                .rsplit_once(prefix)
                .and_then(|(_, tail)| tail.strip_suffix(action))
                .is_some_and(|id| !id.is_empty() && !id.contains('/'))
        };
        if let Some((_, tail)) = resource_path.rsplit_once("/open-apis/corehr/v2/") {
            match (method, tail) {
                (&http::Method::GET, "onboarding_flows") => {
                    return Some(Self::CorehrRead("/open-apis/corehr/v2/onboarding_flows"));
                }
                (&http::Method::POST, "departments/search") => {
                    return Some(Self::CorehrRead("/open-apis/corehr/v2/departments/search"));
                }
                (&http::Method::POST, "probation/search") => {
                    return Some(Self::CorehrRead("/open-apis/corehr/v2/probation/search"));
                }
                (&http::Method::POST, "severance_pays/query") => {
                    return Some(Self::CorehrRead(
                        "/open-apis/corehr/v2/severance_pays/query",
                    ));
                }
                (&http::Method::POST, "severance_pays/edit") => {
                    return Some(Self::CorehrWrite(
                        "/open-apis/corehr/v2/severance_pays/edit",
                    ));
                }
                (&http::Method::POST, "severance_pays/submit") => {
                    return Some(Self::CorehrWrite(
                        "/open-apis/corehr/v2/severance_pays/submit",
                    ));
                }
                (&http::Method::POST, "severance_pays/revoke") => {
                    return Some(Self::CorehrWrite(
                        "/open-apis/corehr/v2/severance_pays/revoke",
                    ));
                }
                (&http::Method::POST, _)
                    if matches_id("/open-apis/corehr/v2/pre_hires/", "/add_or_remove_approver") =>
                {
                    return Some(Self::CorehrWrite(
                        "/open-apis/corehr/v2/pre_hires/:pre_hire_id/add_or_remove_approver",
                    ));
                }
                _ => {}
            }
        }
        let meetings = "/open-apis/vc/v1/meetings/";
        if method == http::Method::PATCH {
            if matches_id(meetings, "/invite") {
                return Some(Self::VcMeetingControl(
                    "/open-apis/vc/v1/meetings/:meeting_id/invite",
                ));
            }
            if matches_id(meetings, "/set_host") {
                return Some(Self::VC_SET_HOST);
            }
        }
        if method == http::Method::POST && matches_id(meetings, "/kickout") {
            return Some(Self::VcMeetingControl(
                "/open-apis/vc/v1/meetings/:meeting_id/kickout",
            ));
        }
        if let Some((_, tail)) = resource_path.rsplit_once("/open-apis/wiki/v2/spaces/") {
            let mut segments = tail.split('/');
            if segments.next().is_some_and(|id| !id.is_empty()) {
                match (method, segments.next(), segments.next(), segments.next()) {
                    (&http::Method::DELETE, None, None, None) => {
                        return Some(Self::WikiWrite("/open-apis/wiki/v2/spaces/:space_id"));
                    }
                    (&http::Method::DELETE, Some("nodes"), Some(id), None) if !id.is_empty() => {
                        return Some(Self::WikiWrite(
                            "/open-apis/wiki/v2/spaces/:space_id/nodes/:node_token",
                        ));
                    }
                    (&http::Method::POST, Some("nodes"), Some("move_docs_to_wiki"), None) => {
                        return Some(Self::WikiWrite(
                            "/open-apis/wiki/v2/spaces/:space_id/nodes/move_docs_to_wiki",
                        ));
                    }
                    _ => {}
                }
            }
        }
        if method == http::Method::POST
            && matches_id("/open-apis/wiki/v2/nodes/", "/move_wiki_to_docs")
        {
            return Some(Self::WikiMoveToDrive);
        }
        if method == http::Method::GET {
            if resource_path.ends_with("/open-apis/drive/explorer/v2/root_folder/meta") {
                return Some(Self::DriveRootFolder);
            }
            if matches_id("/open-apis/wiki/v2/tasks/", "") {
                return Some(Self::WikiTask);
            }
            if matches_id("/open-apis/vc/v1/meetings/", "")
                && !resource_path.ends_with("/meetings/list_by_no")
            {
                return Some(Self::VcRead("/open-apis/vc/v1/meetings/:meeting_id"));
            }
            if matches_id("/open-apis/vc/v1/meetings/", "/recording") {
                return Some(Self::VcRead(
                    "/open-apis/vc/v1/meetings/:meeting_id/recording",
                ));
            }
            if matches_id("/open-apis/vc/v1/notes/", "") {
                return Some(Self::VcRead("/open-apis/vc/v1/notes/:note_id"));
            }
            if matches_id("/open-apis/vc/v1/notes/", "/unified_note_transcript") {
                return Some(Self::VcRead(
                    "/open-apis/vc/v1/notes/:note_id/unified_note_transcript",
                ));
            }
            if resource_path.ends_with("/open-apis/vc/v1/exports/download") {
                return Some(Self::VcExport);
            }
            if matches_id("/open-apis/acs/v1/access_records/", "/access_photo") {
                return Some(Self::AcsAccessPhoto);
            }
            if matches_id("/open-apis/acs/v1/users/", "/face") {
                return Some(Self::AcsUserFace);
            }
            if matches_id("/open-apis/corehr/v1/files/", "") {
                return Some(Self::CorehrFile);
            }
        } else if method == http::Method::POST
            && matches_id("/open-apis/corehr/v2/signature_files/", "/download")
        {
            return Some(Self::CorehrSignatureFile);
        }
        // Match the full prefix so a token named "open-apis" stays in the ID slot.
        if let Some((_, tail)) = path
            .trim_end_matches('/')
            .rsplit_once("/open-apis/minutes/v1/minutes/")
        {
            let (token, action) = tail.split_once('/').unwrap_or((tail, ""));
            if !token.is_empty() {
                match (method, action) {
                    (&http::Method::GET, "") => {
                        return Some(Self::MinutesRead(
                            "/open-apis/minutes/v1/minutes/:minute_token",
                        ));
                    }
                    (&http::Method::GET, "media") => {
                        return Some(Self::MinutesRead(
                            "/open-apis/minutes/v1/minutes/:minute_token/media",
                        ));
                    }
                    (&http::Method::GET, "statistics") => {
                        return Some(Self::MinutesRead(
                            "/open-apis/minutes/v1/minutes/:minute_token/statistics",
                        ));
                    }
                    (&http::Method::GET, "artifacts") => return Some(Self::MinutesArtifacts),
                    (&http::Method::GET, "transcript") => return Some(Self::MinutesTranscript),
                    (&http::Method::GET, "transcript/speakerlist") => {
                        return Some(Self::MinutesSpeakers);
                    }
                    (&http::Method::PUT, "transcript/speaker") => {
                        return Some(Self::MinutesEdit(
                            "/open-apis/minutes/v1/minutes/:minute_token/transcript/speaker",
                        ));
                    }
                    (&http::Method::PUT, "transcript/word") => {
                        return Some(Self::MinutesEdit(
                            "/open-apis/minutes/v1/minutes/:minute_token/transcript/word",
                        ));
                    }
                    (&http::Method::PATCH, "") => {
                        return Some(Self::MinutesEdit(
                            "/open-apis/minutes/v1/minutes/:minute_token",
                        ));
                    }
                    (&http::Method::PUT, "summary") => {
                        return Some(Self::MinutesEdit(
                            "/open-apis/minutes/v1/minutes/:minute_token/summary",
                        ));
                    }
                    (&http::Method::POST, "clip") => return Some(Self::MINUTES_CLIP),
                    (&http::Method::POST, "todo") => {
                        return Some(Self::MinutesEdit(
                            "/open-apis/minutes/v1/minutes/:minute_token/todo",
                        ));
                    }
                    (&http::Method::POST, "permissions/apply") => {
                        return Some(Self::MinutesPermissionApply);
                    }
                    _ => {}
                }
            }
        }
        // Mailbox, draft and message IDs can themselves be named "open-apis".
        if let Some((mailbox, action)) = path
            .trim_end_matches('/')
            .rsplit_once("/open-apis/mail/v1/user_mailboxes/")
            .map(|(_, tail)| tail)
            .and_then(|tail| tail.split_once('/'))
            && !mailbox.is_empty()
        {
            let template = match (method, action) {
                (&http::Method::GET, "messages") => {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages"
                }
                (&http::Method::GET, action)
                    if action
                        .strip_prefix("messages/")
                        .is_some_and(|id| !id.contains('/')) =>
                {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id"
                }
                (&http::Method::POST, "messages/batch_get") => {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/batch_get"
                }
                (&http::Method::POST, "search") => {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/search"
                }
                (&http::Method::PUT, action)
                    if action
                        .strip_prefix("messages/")
                        .and_then(|s| s.strip_suffix("/modify"))
                        .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
                {
                    return Some(Self::MailWrite(MAIL_MESSAGE_MODIFY));
                }
                (&http::Method::POST, "messages/batch_modify") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/batch_modify",
                    ));
                }
                (&http::Method::POST, "messages/batch_trash") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/batch_trash",
                    ));
                }
                (&http::Method::POST, "threads/batch_modify") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/batch_modify",
                    ));
                }
                (&http::Method::POST, "threads/batch_trash") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/batch_trash",
                    ));
                }
                (&http::Method::POST, "messages/send") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/send",
                    ));
                }
                (&http::Method::GET, "settings/auto_reply") => MAIL_AUTO_REPLY,
                (&http::Method::PUT, "settings/auto_reply") => {
                    return Some(Self::MailWrite(MAIL_AUTO_REPLY));
                }
                (&http::Method::GET, "settings/auto_reply/images/download_url") => {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/settings/auto_reply/images/download_url"
                }
                (&http::Method::GET, "allow_senders") => {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/allow_senders"
                }
                (&http::Method::GET, "blocked_senders") => {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/blocked_senders"
                }
                (&http::Method::GET, "labels") => {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels"
                }
                (&http::Method::POST, "allow_senders/batch_create") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/allow_senders/batch_create",
                    ));
                }
                (&http::Method::POST, "allow_senders/batch_remove") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/allow_senders/batch_remove",
                    ));
                }
                (&http::Method::POST, "blocked_senders/batch_create") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/blocked_senders/batch_create",
                    ));
                }
                (&http::Method::POST, "blocked_senders/batch_remove") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/blocked_senders/batch_remove",
                    ));
                }
                (&http::Method::GET, action)
                    if action
                        .strip_prefix("folders/")
                        .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
                {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/folders/:folder_id"
                }
                (&http::Method::GET, action)
                    if action
                        .strip_prefix("labels/")
                        .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
                {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels/:label_id"
                }
                (&http::Method::GET | &http::Method::POST, "folders") => {
                    let template = "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/folders";
                    if method == http::Method::POST {
                        return Some(Self::MailWrite(template));
                    }
                    template
                }
                (&http::Method::PATCH | &http::Method::DELETE, action)
                    if action
                        .strip_prefix("folders/")
                        .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
                {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/folders/:folder_id",
                    ));
                }
                (&http::Method::POST, "labels") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels",
                    ));
                }
                (&http::Method::POST, "drafts") => {
                    return Some(Self::MailWrite(
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts",
                    ));
                }
                (&http::Method::GET | &http::Method::POST, action)
                    if action
                        .strip_prefix("messages/")
                        .and_then(|s| s.strip_suffix("/recall"))
                        .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
                {
                    let template = "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/recall";
                    if method == http::Method::POST {
                        return Some(Self::MailWrite(template));
                    }
                    template
                }
                (&http::Method::POST, action) => {
                    let (resource, tail) = action.split_once('/')?;
                    let (id, operation) = tail.split_once('/')?;
                    if id.is_empty() {
                        return None;
                    }
                    return match (resource, operation) {
                        ("drafts", "send") => Some(Self::MailWrite(
                            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts/:draft_id/send",
                        )),
                        ("threads", "modify") => Some(Self::MailWrite(
                            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/:thread_id/modify",
                        )),
                        ("threads", "trash") => Some(Self::MailWrite(
                            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/:thread_id/trash",
                        )),
                        ("messages", "trash") => Some(Self::MailWrite(
                            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/trash",
                        )),
                        ("messages", "cancel_scheduled_send") => Some(Self::MailWrite(
                            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/cancel_scheduled_send",
                        )),
                        _ => None,
                    };
                }
                (&http::Method::GET, "drafts") => {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts"
                }
                (&http::Method::GET | &http::Method::PUT | &http::Method::DELETE, action)
                    if action
                        .strip_prefix("drafts/")
                        .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
                {
                    let template =
                        "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts/:draft_id";
                    if method != http::Method::GET {
                        return Some(Self::MailWrite(template));
                    }
                    template
                }
                (&http::Method::GET, action)
                    if action
                        .strip_prefix("messages/")
                        .and_then(|s| s.strip_suffix("/send_status"))
                        .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
                {
                    "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/send_status"
                }
                (&http::Method::GET, action) => {
                    let (resource, id) = action
                        .strip_suffix("/attachments/download_url")?
                        .split_once('/')?;
                    if id.is_empty() || id.contains('/') {
                        return None;
                    }
                    match resource {
                        "messages" => {
                            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/attachments/download_url"
                        }
                        "templates" => {
                            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id/attachments/download_url"
                        }
                        _ => return None,
                    }
                }
                _ => return None,
            };
            return Some(Self::MailRead(template));
        }
        let (_, raw_route) = path.rsplit_once("/open-apis/")?;
        let route = raw_route.trim_end_matches('/');
        if method == http::Method::POST
            && let Some(operation) = route.strip_prefix("calendar/v4/freebusy/")
        {
            let template = match operation {
                "suggestion" => "/open-apis/calendar/v4/freebusy/suggestion",
                "room_find" => "/open-apis/calendar/v4/freebusy/room_find",
                "room_availability_check" => {
                    "/open-apis/calendar/v4/freebusy/room_availability_check"
                }
                _ => return None,
            };
            return Some(Self::CalendarFreeBusy(template));
        }
        if method == http::Method::PATCH
            && let Some((token, "secure_label")) = route
                .strip_prefix("drive/v2/files/")
                .and_then(|tail| tail.split_once('/'))
            && !token.is_empty()
        {
            return Some(Self::DriveSecureLabel(
                "/open-apis/drive/v2/files/:file_token/secure_label",
            ));
        }
        match route {
            "drive/v2/my_secure_labels" if method == http::Method::GET => {
                return Some(Self::DriveSecureLabel(
                    "/open-apis/drive/v2/my_secure_labels",
                ));
            }
            "im/v2/chats/search" if method == http::Method::POST => {
                return Some(Self::ImRead("/open-apis/im/v2/chats/search"));
            }
            "im/v1/chats/batch_query" if method == http::Method::POST => {
                return Some(Self::ImRead("/open-apis/im/v1/chats/batch_query"));
            }
            "im/v1/flags" if matches!(*method, http::Method::GET | http::Method::POST) => {
                return Some(Self::ImFeed("/open-apis/im/v1/flags"));
            }
            "im/v1/flags/cancel" if method == http::Method::POST => {
                return Some(Self::ImFeed("/open-apis/im/v1/flags/cancel"));
            }
            "im/v2/feed_shortcuts" if matches!(*method, http::Method::GET | http::Method::POST) => {
                return Some(Self::ImFeed("/open-apis/im/v2/feed_shortcuts"));
            }
            "im/v2/feed_shortcuts/remove" if method == http::Method::POST => {
                return Some(Self::ImFeed("/open-apis/im/v2/feed_shortcuts/remove"));
            }
            "bot/v3/bot_menu"
                if matches!(
                    *method,
                    http::Method::GET | http::Method::POST | http::Method::DELETE
                ) =>
            {
                return Some(Self::BotMenu);
            }
            "attendance/v1/archive_rule/del_report" if method == http::Method::POST => {
                return Some(Self::AttendanceReportDelete);
            }
            "attendance/v1/user_stats_datas/query" if method == http::Method::POST => {
                return Some(Self::AttendanceStats(
                    "/open-apis/attendance/v1/user_stats_datas/query",
                ));
            }
            "attendance/v1/user_stats_views/query" if method == http::Method::POST => {
                return Some(Self::AttendanceStats(
                    "/open-apis/attendance/v1/user_stats_views/query",
                ));
            }
            _ if method == http::Method::PUT
                && route
                    .strip_prefix("attendance/v1/user_stats_views/")
                    .is_some_and(|id| !id.is_empty() && !id.contains('/')) =>
            {
                return Some(Self::AttendanceStats(
                    "/open-apis/attendance/v1/user_stats_views/:user_stats_view_id",
                ));
            }
            "attendance/v1/user_tasks/query" if method == http::Method::POST => {
                return Some(Self::AttendanceTasks);
            }
            "approval/v4/instances/initiate" => return Some(Self::ApprovalInitiation),
            "contact/v3/users/search" if method == http::Method::POST => {
                return Some(Self::ContactUserSearch);
            }
            "profile/v2/user_profiles/batch_query" => return Some(Self::UserProfiles),
            "admin/v1/ai_usage_log/query_list" if method == http::Method::POST => {
                return Some(Self::AdminAiUsage);
            }
            "minutes/v1/minutes/search" if method == http::Method::POST => {
                return Some(Self::MinutesSearch);
            }
            "minutes/v1/minutes/upload" if method == http::Method::POST => {
                return Some(Self::MinutesUpload);
            }
            "vc/v1/meetings/search" if method == http::Method::POST => {
                return Some(Self::VcRead("/open-apis/vc/v1/meetings/search"));
            }
            "vc/v1/bots/invite" if method == http::Method::POST => {
                return Some(Self::VcBotControl("/open-apis/vc/v1/bots/invite"));
            }
            "vc/v1/bots/end" if method == http::Method::POST => {
                return Some(Self::VcBotControl("/open-apis/vc/v1/bots/end"));
            }
            "task/v2/tasks/search" if method == http::Method::POST => {
                return Some(Self::TaskRead("/open-apis/task/v2/tasks/search"));
            }
            "task/v2/tasklists/search" if method == http::Method::POST => {
                return Some(Self::TaskRead("/open-apis/task/v2/tasklists/search"));
            }
            "task/v2/task_v2/list_related_task" if method == http::Method::GET => {
                return Some(Self::TaskRead(
                    "/open-apis/task/v2/task_v2/list_related_task",
                ));
            }
            "task/v2/agent/register_agent"
            | "task/v2/agent/update_agent_profile"
            | "task/v2/agent_task_step_info/append_task_steps"
                if method == http::Method::POST =>
            {
                return Some(Self::TaskAgent);
            }
            _ => {}
        }
        if let Some((_, "nodes")) = route
            .strip_prefix("mindnote/v1/mindnotes/")
            .and_then(|path| path.split_once('/'))
            && matches!(*method, http::Method::GET | http::Method::POST)
        {
            return Some(Self::MindnoteNodes);
        }
        if let Some(calendar) = route.strip_prefix("calendar/v4/calendars/")
            && method == http::Method::POST
        {
            let (_, event) = calendar.split_once("/events/")?;
            if event == "search_event" {
                return Some(Self::CalendarSearch);
            }
            if event.ends_with("/share_info") {
                return Some(Self::CalendarShare);
            }
        }
        if let Some(file) = route.strip_prefix("drive/v1/files/") {
            // The legacy DELETE on the same file path keeps its own error behavior.
            return match file.split_once('/') {
                Some((_, "new_comments")) => Some(Self::DriveComment),
                None if method == http::Method::PATCH => Some(Self::DriveTitle),
                _ => None,
            };
        }
        if route.starts_with("drive/v2/quota_details/") {
            return Some(Self::DriveQuota);
        }
        let app = raw_route.strip_prefix("spark/v1/apps/")?;
        let (_, route) = app.split_once('/')?;
        match route.split('/').next()? {
            "members" | "member-settings" => Some(Self::Collaborator),
            "db" if route == "db/changelog_list" => Some(Self::DdlChanges),
            _ => None,
        }
    }

    /// Raw paths can contain literal IDs even when the typed route uses placeholders.
    pub(super) fn path_template(self) -> Option<&'static str> {
        match self {
            Self::Messaging(route) => Some(route.template),
            Self::AutomationTriggerList => Some("/open-apis/spark/v1/apps/:app_id/triggers"),
            Self::AutomationTrigger => Some("/open-apis/spark/v1/apps/:app_id/triggers/:name"),
            Self::AutomationWebhook(template) => Some(template),
            Self::OpenApiKeyList => Some("/open-apis/spark/v1/apps/:app_id/oapi_apikeys"),
            Self::OpenApiKey => Some("/open-apis/spark/v1/apps/:app_id/oapi_apikeys/:key_id"),
            Self::OpenApiKeyRefresh => {
                Some("/open-apis/spark/v1/apps/:app_id/oapi_apikeys/:key_id/refresh")
            }
            Self::SparkCache => Some("/open-apis/spark/v1/apps/:app_id/cache"),
            Self::SparkCacheClear => Some("/open-apis/spark/v1/apps/:app_id/cache/clear"),
            Self::SparkDbDevInit => Some("/open-apis/spark/v1/apps/:app_id/db_dev_init"),
            Self::SparkDbRecovery => Some("/open-apis/spark/v1/apps/:app_id/db/env_recovery"),
            Self::SparkDbRecoveryDiff => {
                Some("/open-apis/spark/v1/apps/:app_id/db/env_recovery_diff_status")
            }
            Self::SparkDbRecoveryApply => {
                Some("/open-apis/spark/v1/apps/:app_id/db/env_recovery_apply_status")
            }
            Self::SparkAppExport => Some("/open-apis/spark/v1/apps/export"),
            Self::SparkTableExport => Some("/open-apis/spark/v1/apps/:app_id/db/data_export"),
            Self::SparkTableImport => Some("/open-apis/spark/v1/apps/:app_id/db/data_import"),
            Self::SparkRoleList => Some("/open-apis/spark/v1/apps/:app_id/roles"),
            Self::SparkRoleDetail => Some("/open-apis/spark/v1/apps/:app_id/roles/:role_id"),
            Self::SparkRoleMembers => {
                Some("/open-apis/spark/v1/apps/:app_id/roles/:role_id/member_list")
            }
            Self::SparkRoleAdd => {
                Some("/open-apis/spark/v1/apps/:app_id/roles/:role_id/member_add")
            }
            Self::SparkRoleRemove => {
                Some("/open-apis/spark/v1/apps/:app_id/roles/:role_id/member_remove")
            }
            Self::SparkUserRoles => Some("/open-apis/spark/v1/apps/:app_id/user_role_list"),
            Self::SparkEnvVarList => Some("/open-apis/spark/v1/apps/:app_id/env_vars"),
            Self::SparkEnvVarSet => {
                Some("/open-apis/spark/v1/apps/:app_id/create_or_update_env_var")
            }
            Self::SparkEnvVarDelete => Some("/open-apis/spark/v1/apps/:app_id/delete_env_vars"),
            Self::SparkLogs => Some("/open-apis/spark/v1/apps/:app_id/search_logs"),
            Self::SparkTraceSearch => Some("/open-apis/spark/v1/apps/:app_id/search_traces"),
            Self::SparkTrace => Some("/open-apis/spark/v1/apps/:app_id/trace"),
            Self::SparkStackTrace => Some("/open-apis/spark/v1/apps/:app_id/resolve_stack_trace"),
            Self::SparkMetrics => Some("/open-apis/spark/v1/apps/:app_id/query_metrics_data"),
            Self::SparkAvailableScope => Some("/open-apis/spark/v1/available_scope"),
            Self::SparkReleaseUpdate => {
                Some("/open-apis/spark/v1/apps/:app_id/releases/:release_id")
            }
            Self::SparkOverview => Some("/open-apis/spark/v1/apps/:app_id/analytics/overview"),
            Self::SparkCreditUsage => Some("/open-apis/spark/v1/apps/:app_id/credit_usage"),
            Self::SparkAnalytics => Some("/open-apis/spark/v1/apps/:app_id/query_analytics_data"),
            Self::CalendarSearch => {
                Some("/open-apis/calendar/v4/calendars/:calendar_id/events/search_event")
            }
            Self::CalendarShare => {
                Some("/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/share_info")
            }
            Self::ImChatMemberList => Some("/open-apis/im/v1/chats/:chat_id/members/list"),
            Self::ContactUserSearch => Some("/open-apis/contact/v3/users/search"),
            Self::UserProfiles => Some("/open-apis/profile/v2/user_profiles/batch_query"),
            Self::DriveHistory => Some("/open-apis/drive/v1/files/:file_token/history"),
            Self::DriveDownload => Some("/open-apis/drive/v1/files/:file_token/download"),
            Self::DriveTitle => Some("/open-apis/drive/v1/files/:file_token"),
            Self::DriveRootFolder => Some("/open-apis/drive/explorer/v2/root_folder/meta"),
            Self::WikiWrite(path) => Some(path),
            Self::WikiMoveToDrive => Some("/open-apis/wiki/v2/nodes/:node_token/move_wiki_to_docs"),
            Self::WikiTask => Some("/open-apis/wiki/v2/tasks/:task_id"),
            Self::DriveComment => Some("/open-apis/drive/v1/files/:file_token/new_comments"),
            Self::DrivePermissionApply => {
                Some("/open-apis/drive/v1/permissions/:token/members/apply")
            }
            Self::DriveQuota => Some("/open-apis/drive/v2/quota_details/:quota_detail_id"),
            Self::MindnoteNodes => Some("/open-apis/mindnote/v1/mindnotes/:mindnote_id/nodes"),
            Self::AdminAiUsage => Some("/open-apis/admin/v1/ai_usage_log/query_list"),
            Self::MinutesSearch => Some("/open-apis/minutes/v1/minutes/search"),
            Self::MinutesUpload => Some("/open-apis/minutes/v1/minutes/upload"),
            Self::VcExport => Some("/open-apis/vc/v1/exports/download"),
            Self::AcsAccessPhoto => {
                Some("/open-apis/acs/v1/access_records/:access_record_id/access_photo")
            }
            Self::AcsUserFace => Some("/open-apis/acs/v1/users/:user_id/face"),
            Self::CorehrFile => Some("/open-apis/corehr/v1/files/:id"),
            Self::CorehrSignatureFile => {
                Some("/open-apis/corehr/v2/signature_files/:signature_file_id/download")
            }
            Self::MinutesArtifacts => Some("/open-apis/minutes/v1/minutes/:minute_token/artifacts"),
            Self::MinutesTranscript => {
                Some("/open-apis/minutes/v1/minutes/:minute_token/transcript")
            }
            Self::MinutesSpeakers => {
                Some("/open-apis/minutes/v1/minutes/:minute_token/transcript/speakerlist")
            }
            Self::MinutesPermissionApply => {
                Some("/open-apis/minutes/v1/minutes/:minute_token/permissions/apply")
            }
            Self::WhiteboardExport => Some("/open-apis/board/v1/whiteboards/:whiteboard_id/export"),
            Self::BotMenu => Some("/open-apis/bot/v3/bot_menu"),
            Self::AttendanceReportDelete => {
                Some("/open-apis/attendance/v1/archive_rule/del_report")
            }
            Self::AttendanceTasks => Some("/open-apis/attendance/v1/user_tasks/query"),
            Self::Agent(template)
            | Self::Coworker(template)
            | Self::CorehrRead(template)
            | Self::CorehrWrite(template)
            | Self::AttendanceStats(template)
            | Self::CalendarFreeBusy(template)
            | Self::CalendarEvent(template)
            | Self::DriveSecureLabel(template)
            | Self::DrivePreview(template)
            | Self::DriveVersionWrite(template)
            | Self::MinutesRead(template)
            | Self::MinutesEdit(template)
            | Self::ImRead(template)
            | Self::PrivateOperation(template)
            | Self::Credential(template)
            | Self::MailRead(template)
            | Self::MailWrite(template)
            | Self::TaskRead(template)
            | Self::ImFeed(template)
            | Self::VcRead(template)
            | Self::VcMeetingControl(template)
            | Self::VcBotControl(template)
            | Self::OkrComment(template)
            | Self::BaseSchema(template)
            | Self::BaseRecords(template) => Some(template),
            _ => None,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::PrivateOperation(_) | Self::Messaging(_) => "service request",
            Self::Credential(_) => "credential",
            Self::ApprovalInitiation => "Approval initiation",
            Self::CalendarSearch | Self::CalendarShare | Self::CalendarEvent(_) => "Calendar event",
            Self::CalendarFreeBusy(_) => "Calendar scheduling",
            Self::ContactUserSearch => "Contact user search",
            Self::ImChatMemberList => "IM chat member list",
            Self::ImRead(_) => "IM read",
            Self::ImFeed(_) => "IM feed",
            Self::OkrComment(_) => "OKR comment",
            Self::UserProfiles => "User profiles",
            Self::DriveTitle => "Drive file title",
            Self::DriveRootFolder => "Drive root folder",
            Self::WikiWrite(_) => "Wiki write",
            Self::WikiMoveToDrive => "Wiki move to Drive",
            Self::WikiTask => "Wiki task",
            Self::DrivePreview(_) => "Drive media preview",
            Self::DriveHistory => "Drive file history",
            Self::DriveDownload => "Drive file download",
            Self::DriveVersionWrite(_) => "Drive file version change",
            Self::DriveComment => "Drive comment",
            Self::DriveQuota => "Drive quota",
            Self::DrivePermissionApply => "Drive permission request",
            Self::DriveSecureLabel(_) => "Drive secure label",
            Self::MindnoteNodes => "Mindnote nodes",
            Self::MinutesUpload => "Minutes upload",
            Self::MinutesSearch => "Minutes search",
            Self::AdminAiUsage => "Admin AI usage logs",
            Self::VcExport => "VC export",
            Self::AcsAccessPhoto => "ACS access photo",
            Self::AcsUserFace => "ACS user face",
            Self::CorehrRead(_) | Self::CorehrWrite(_) => "CoreHR workflow",
            Self::CorehrFile => "CoreHR file",
            Self::CorehrSignatureFile => "CoreHR signature file",
            Self::MinutesArtifacts => "Minutes artifacts",
            Self::MinutesTranscript => "Minutes transcript",
            Self::MinutesSpeakers => "Minutes speakers",
            Self::MinutesPermissionApply => "Minutes permission request",
            Self::MinutesRead(_) => "Minutes read",
            Self::MinutesEdit(_) => "Minutes edit",
            Self::WhiteboardExport => "Whiteboard export",
            Self::Agent(_) => "Agent",
            Self::Coworker(_) => "Coworker",
            Self::TaskAgent => "Task agent",
            Self::MailRead(_) => "Mail read",
            Self::MailWrite(_) => "Mail write",
            Self::BotMenu => "Bot menu",
            Self::AttendanceReportDelete => "Attendance report deletion",
            Self::AttendanceStats(_) => "Attendance statistics",
            Self::AttendanceTasks => "Attendance task query",
            Self::TaskRead(_) => "Task read",
            Self::VcRead(_) => "VC meeting or note",
            Self::VcMeetingControl(_) => "VC meeting control",
            Self::VcBotControl(_) => "VC bot meeting control",
            Self::BaseSchema(_) => "Base schema",
            Self::BaseRecords(_) => "Base records",
            Self::Collaborator => "Spark collaborator",
            Self::SparkRoleList
            | Self::SparkRoleDetail
            | Self::SparkRoleMembers
            | Self::SparkRoleAdd
            | Self::SparkRoleRemove
            | Self::SparkUserRoles => "Spark role",
            Self::AutomationTriggerList | Self::AutomationTrigger | Self::AutomationWebhook(_) => {
                "Spark automation trigger"
            }
            Self::OpenApiKeyList | Self::OpenApiKey | Self::OpenApiKeyRefresh => {
                "Spark OpenAPI key"
            }
            Self::SqlCommands => "Spark SQL",
            Self::DdlChanges => "Spark DDL history",
            Self::SparkCache | Self::SparkCacheClear => "Spark runtime cache",
            Self::SparkDbDevInit => "Spark database environment creation",
            Self::SparkDbRecovery | Self::SparkDbRecoveryDiff | Self::SparkDbRecoveryApply => {
                "Spark database recovery"
            }
            Self::SparkAppExport => "Spark app export",
            Self::SparkTableExport => "Spark table export",
            Self::SparkTableImport => "Spark table import",
            Self::SparkEnvVarList | Self::SparkEnvVarSet | Self::SparkEnvVarDelete => {
                "Spark environment variables"
            }
            Self::SparkLogs => "Spark logs",
            Self::SparkTraceSearch | Self::SparkTrace => "Spark traces",
            Self::SparkStackTrace => "Spark stack trace",
            Self::SparkMetrics => "Spark metrics",
            Self::SparkAvailableScope => "Spark available scope",
            Self::SparkReleaseUpdate => "Spark release update",
            Self::SparkCreditUsage => "Spark credit usage",
            Self::SparkAnalytics | Self::SparkOverview => "Spark analytics",
            #[cfg(feature = "ws")]
            Self::WsBootstrap => "WebSocket bootstrap",
            #[cfg(feature = "ws")]
            Self::WsTenantToken => "WebSocket tenant token bootstrap",
            #[cfg(feature = "ws")]
            Self::WsUserBinding => "WebSocket user binding",
        }
    }

    pub(super) fn read_only_post(self) -> bool {
        match self {
            Self::Messaging(route) => route.is_read(),
            Self::CalendarSearch
            | Self::CalendarFreeBusy(_)
            | Self::ContactUserSearch
            | Self::ImRead(_)
            | Self::UserProfiles
            | Self::MinutesSearch
            | Self::AdminAiUsage
            | Self::VcRead(_)
            | Self::CorehrRead(_)
            | Self::CorehrSignatureFile
            | Self::MailRead(_)
            | Self::AttendanceStats(_)
            | Self::AttendanceTasks
            | Self::TaskRead(_)
            | Self::SparkUserRoles
            | Self::SparkEnvVarList
            | Self::SparkLogs
            | Self::SparkTraceSearch
            | Self::SparkTrace
            | Self::SparkStackTrace
            | Self::SparkMetrics
            | Self::SparkAnalytics
            | Self::BaseRecords(
                "/open-apis/base/v3/bases/tables/forms/detail"
                | "/open-apis/base/v3/bases/:base_token/tables/:table_id/get_attachments"
                | "/open-apis/base/v3/bases/:base_token/tables/:table_id/records/batch_get",
            )
            | Self::BaseSchema("/open-apis/base/v3/bases/:base_token/blocks/list") => true,
            _ => false,
        }
    }

    pub(super) fn gateway_diagnostics(self, method: &http::Method) -> bool {
        matches!(
            self,
            Self::PrivateOperation(_)
                | Self::Messaging(_)
                | Self::Credential(_)
                | Self::Agent(_)
                | Self::Coworker(_)
                | Self::Collaborator
                | Self::AutomationTriggerList
                | Self::AutomationTrigger
                | Self::AutomationWebhook(_)
                | Self::OpenApiKeyList
                | Self::OpenApiKey
                | Self::OpenApiKeyRefresh
                | Self::SparkCache
                | Self::SparkCacheClear
                | Self::SparkDbDevInit
                | Self::SparkDbRecovery
                | Self::SparkDbRecoveryDiff
                | Self::SparkDbRecoveryApply
                | Self::SparkTableImport
                | Self::SparkRoleList
                | Self::SparkRoleDetail
                | Self::SparkRoleAdd
                | Self::SparkRoleRemove
                | Self::SparkUserRoles
                | Self::ImRead(_)
                | Self::MailRead(_)
                | Self::MailWrite(_)
                | Self::BotMenu
                | Self::AttendanceReportDelete
                | Self::AttendanceStats(_)
                | Self::AttendanceTasks
                | Self::TaskRead(_)
                | Self::VcRead(_)
                | Self::VcMeetingControl(_)
                | Self::VcBotControl(_)
                | Self::OkrComment(_)
                | Self::DrivePermissionApply
                | Self::WikiMoveToDrive
                | Self::WikiWrite(_)
                | Self::DriveSecureLabel(_)
                | Self::DrivePreview(_)
                | Self::DriveVersionWrite(_)
                | Self::MinutesUpload
                | Self::MinutesSearch
                | Self::AdminAiUsage
                | Self::CorehrRead(_)
                | Self::CorehrWrite(_)
                | Self::CorehrSignatureFile
                | Self::MinutesPermissionApply
                | Self::MinutesEdit(_)
                | Self::WhiteboardExport
                | Self::SparkEnvVarList
                | Self::SparkEnvVarSet
                | Self::SparkEnvVarDelete
                | Self::SparkLogs
                | Self::SparkTraceSearch
                | Self::SparkTrace
                | Self::SparkStackTrace
                | Self::SparkMetrics
                | Self::SparkAnalytics
                | Self::SparkOverview
                | Self::SparkCreditUsage
                | Self::SparkAvailableScope
                | Self::SparkReleaseUpdate
                | Self::BaseSchema(_)
                | Self::BaseRecords(_)
        ) || method == http::Method::GET
    }

    pub(super) fn decode_redirect(self) -> bool {
        self == Self::Collaborator
    }

    // Only carry a numeric platform code and a diagnostic ID across this boundary.
    pub(crate) fn rejection(
        self,
        response: &ApiResp,
        code: i64,
        body_id: Option<&str>,
    ) -> CodeError {
        let body_id = body_id.filter(|id| !id.trim().is_empty());
        // OpenAPI key token errors historically prefer the platform's log ID.
        let key_request = matches!(
            self,
            Self::OpenApiKeyList | Self::OpenApiKey | Self::OpenApiKeyRefresh
        );
        let id = if key_request && super::is_token_invalid_error(code) {
            body_id.or_else(|| response.diagnostic_id())
        } else {
            response.diagnostic_id().or(body_id)
        };
        let pending_delivery = matches!(
            self,
            Self::Messaging(route) if route.pending_delivery(code)
        );
        let msg = if pending_delivery {
            "message delivery in progress".to_owned()
        } else if key_request {
            format!("{} request rejected", self.name())
        } else {
            format!(
                "{} request rejected (HTTP {})",
                self.name(),
                response.status_code
            )
        };
        CodeError {
            code,
            status: Some(response.status_code),
            oauth_rejection: None,
            pending_delivery,
            msg,
            error: id.map(|id| CodeErrorInfo {
                log_id: Some(id.to_owned()),
                ..Default::default()
            }),
        }
    }

    pub(crate) fn redact_error(self, response: &ApiResp, error: LarkError) -> LarkError {
        match error {
            LarkError::Api(error) => self
                .rejection(
                    response,
                    error.code,
                    error.error.as_ref().and_then(|info| info.log_id.as_deref()),
                )
                .into(),
            LarkError::Json(_) if matches!(self, Self::Agent(_) | Self::Coworker(_)) => {
                crate::service::agent::AgentFailure::InvalidData.error(Some(response))
            }
            LarkError::Transport(_) if matches!(self, Self::Agent(_) | Self::Coworker(_)) => {
                crate::service::agent::AgentFailure::HttpStatus.error(Some(response))
            }
            LarkError::Json(error) => crate::TransportError::InvalidResponse {
                resource: self.name(),
                source: error.redacted().response(response),
            }
            .into(),
            other => other,
        }
    }
}
