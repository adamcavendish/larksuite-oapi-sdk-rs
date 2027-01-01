use super::V1;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    RestRequest, validate_path_id, validate_tenant_json, validate_user_json,
    validate_user_or_tenant_json,
};

/// Agent artifact.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct AgentArtifact {
    /// Artifact ID.
    #[serde(default)]
    pub artifact_id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// URL.
    #[serde(default)]
    pub url: Option<String>,
}
redacted_debug!(AgentArtifact);

/// Agent chat message.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct AgentChatMessage {
    /// Type.
    #[serde(default, rename = "type")]
    pub type_: Option<String>,
    /// Text.
    #[serde(default)]
    pub text: Option<String>,
    /// Agent artifact ID.
    #[serde(default)]
    pub agent_artifact_id: Option<String>,
    /// Artifact type.
    #[serde(default)]
    pub artifact_type: Option<String>,
}
redacted_debug!(AgentChatMessage);

/// Agent chat session.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct AgentChatSession {
    /// Session ID.
    #[serde(default)]
    pub session_id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
    /// Created at.
    #[serde(default)]
    pub created_at: Option<f64>,
    /// Last chat at.
    #[serde(default)]
    pub last_chat_at: Option<f64>,
}
redacted_debug!(AgentChatSession);

/// Agent chat turn.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct AgentChatTurn {
    /// Agent chat ID.
    #[serde(default)]
    pub agent_chat_id: Option<String>,
    /// Created at.
    #[serde(default)]
    pub created_at: Option<f64>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
}
redacted_debug!(AgentChatTurn);

/// Agent user message.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct AgentUserMessage {
    /// Content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<Vec<AgentUserMessageContent>>,
    /// Agent attachment IDs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_attachment_ids: Option<Vec<String>>,
}
redacted_debug!(AgentUserMessage);

/// Agent user message content.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct AgentUserMessageContent {
    /// Type.
    #[serde(skip_serializing_if = "Option::is_none", rename = "type")]
    pub type_: Option<String>,
    /// Text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}
redacted_debug!(AgentUserMessageContent);

/// App stat.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct AppStat {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Avg daily active user num.
    #[serde(default)]
    pub avg_daily_active_user_num: Option<f64>,
    /// Avg daily run num.
    #[serde(default)]
    pub avg_daily_run_num: Option<f64>,
    /// Avg daily credit usage.
    #[serde(default)]
    pub avg_daily_credit_usage: Option<f64>,
    /// Total credit usage.
    #[serde(default)]
    pub total_credit_usage: Option<f64>,
    /// Owner.
    #[serde(default)]
    pub owner: Option<LookupWithAvatar>,
    /// App created at.
    #[serde(default)]
    pub app_created_at: Option<String>,
}
redacted_debug!(AppStat);

/// Request body for check agent agent visibility.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CheckAgentAgentVisibilityReqBody {
    /// Channel type.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel_type: Option<String>,
}
redacted_debug!(CheckAgentAgentVisibilityReqBody);

/// Response data for check agent agent visibility.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CheckAgentAgentVisibilityRespData {
    /// Visibility.
    #[serde(default)]
    pub visibility: Option<bool>,
}
redacted_debug!(CheckAgentAgentVisibilityRespData);

/// Response data for create agent agent attachment.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateAgentAgentAttachmentRespData {
    /// Agent attachment ID.
    #[serde(default)]
    pub agent_attachment_id: Option<String>,
}
redacted_debug!(CreateAgentAgentAttachmentRespData);

/// Request body for create agent agent chat.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CreateAgentAgentChatReqBody {
    /// User message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_message: Option<AgentUserMessage>,
    /// Stream.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream: Option<bool>,
    /// Session ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}
redacted_debug!(CreateAgentAgentChatReqBody);

/// Response data for create agent agent chat.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateAgentAgentChatRespData {
    /// Agent chat ID.
    #[serde(default)]
    pub agent_chat_id: Option<String>,
    /// Session ID.
    #[serde(default)]
    pub session_id: Option<String>,
}
redacted_debug!(CreateAgentAgentChatRespData);

/// Request body for create agent agent chat session.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CreateAgentAgentChatSessionReqBody {
    /// Name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}
redacted_debug!(CreateAgentAgentChatSessionReqBody);

/// Response data for create agent agent chat session.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateAgentAgentChatSessionRespData {
    /// Session ID.
    #[serde(default)]
    pub session_id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Created at.
    #[serde(default)]
    pub created_at: Option<String>,
}
redacted_debug!(CreateAgentAgentChatSessionRespData);

/// Response data for get agent agent artifact.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetAgentAgentArtifactRespData {
    /// Agent artifact.
    #[serde(default)]
    pub agent_artifact: Option<AgentArtifact>,
}
redacted_debug!(GetAgentAgentArtifactRespData);

/// Response data for get agent agent chat.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetAgentAgentChatRespData {
    /// Content.
    #[serde(default)]
    pub content: Option<Vec<AgentChatMessage>>,
    /// Finish reason.
    #[serde(default)]
    pub finish_reason: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
}
redacted_debug!(GetAgentAgentChatRespData);

/// Response data for get agent agent chat session.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetAgentAgentChatSessionRespData {
    /// Session ID.
    #[serde(default)]
    pub session_id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Status.
    #[serde(default)]
    pub status: Option<String>,
    /// Created at.
    #[serde(default)]
    pub created_at: Option<String>,
    /// Last chat at.
    #[serde(default)]
    pub last_chat_at: Option<String>,
    /// Turns.
    #[serde(default)]
    pub turns: Option<AgentChatTurn>,
}
redacted_debug!(GetAgentAgentChatSessionRespData);

/// Response data for list agent agent chat session.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ListAgentAgentChatSessionRespData {
    /// Sessions.
    #[serde(default)]
    pub sessions: Option<Vec<AgentChatSession>>,
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
    /// Opaque cursor for the next page.
    #[serde(default)]
    pub next_page_token: Option<String>,
}
redacted_debug!(ListAgentAgentChatSessionRespData);

/// Response data for list tenant app stat.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ListTenantAppStatRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<AppStat>>,
    /// Opaque cursor from the preceding page.
    #[serde(default)]
    pub page_token: Option<String>,
    /// Whether more results are available.
    #[serde(default)]
    pub has_more: Option<bool>,
}
redacted_debug!(ListTenantAppStatRespData);

/// Lookup with avatar.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct LookupWithAvatar {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Tenant ID.
    #[serde(default)]
    pub tenant_id: Option<String>,
    /// Lark user ID.
    #[serde(default)]
    pub lark_user_id: Option<String>,
    /// Open user ID.
    #[serde(default)]
    pub open_user_id: Option<String>,
    /// Open ID.
    #[serde(default)]
    pub open_id: Option<String>,
}
redacted_debug!(LookupWithAvatar);

/// An Aily attachment is either a binary upload or a document reference.
#[non_exhaustive]
pub enum CreateAgentAgentAttachmentReqBody {
    /// File name and file bytes, up to 40 MiB.
    File(String, Vec<u8>),
    /// Image name and image bytes, up to 5 MiB.
    Image(String, Vec<u8>),
    /// URL of a Feishu document.
    Document(String),
    /// URL of a Base document.
    Bitable(String),
}
redacted_debug!(CreateAgentAgentAttachmentReqBody);
impl CreateAgentAgentAttachmentReqBody {
    fn into_fields(self) -> Result<Vec<crate::req::FormDataField>, LarkError> {
        let (kind, limit) = match &self {
            Self::File(..) => ("file", 40),
            Self::Image(..) => ("image", 5),
            Self::Document(_) => ("feishu_doc", 0),
            Self::Bitable(_) => ("bitable", 0),
        };
        let form = crate::req::FormDataBuilder::new();
        let form = match self {
            Self::File(name, bytes) | Self::Image(name, bytes) => {
                if name.trim().is_empty() || bytes.is_empty() || bytes.len() > limit * 1024 * 1024 {
                    return Err(LarkError::invalid(
                        "attachment",
                        "invalid attachment name or size",
                    ));
                }
                form.file("file", name, bytes, None::<String>)
            }
            Self::Document(url) | Self::Bitable(url) => {
                if url.trim().is_empty() {
                    return Err(LarkError::missing_parameter("doc_url"));
                }
                form.field("doc_url", url)
            }
        };
        Ok(form.field("type", kind).build())
    }
}
impl_resp!(
    GetAgentAgentArtifactResp,
    GetAgentAgentArtifactRespData,
    redacted
);
impl_resp!(
    CreateAgentAgentAttachmentResp,
    CreateAgentAgentAttachmentRespData,
    redacted
);
impl_resp!(
    CreateAgentAgentChatResp,
    CreateAgentAgentChatRespData,
    redacted
);
impl_resp!(GetAgentAgentChatResp, GetAgentAgentChatRespData, redacted);
impl_resp!(
    CreateAgentAgentChatSessionResp,
    CreateAgentAgentChatSessionRespData,
    redacted
);
impl_resp!(
    GetAgentAgentChatSessionResp,
    GetAgentAgentChatSessionRespData,
    redacted
);

/// Query parameters for `agent_session.list`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct ListAgentAgentChatSessionQuery {
    /// Page size.
    pub page_size: Option<i64>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
}
redacted_debug!(ListAgentAgentChatSessionQuery);
impl_resp!(
    ListAgentAgentChatSessionResp,
    ListAgentAgentChatSessionRespData,
    redacted
);
impl_resp!(
    CheckAgentAgentVisibilityResp,
    CheckAgentAgentVisibilityRespData,
    redacted
);

/// Query parameters for `tenant_app_stat.list`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct ListTenantAppStatQuery {
    /// Start of the reporting interval in Unix seconds.
    pub start_at: Option<String>,
    /// End of the reporting interval in Unix seconds.
    pub end_at: Option<String>,
    /// Filter type.
    pub filter_type: Option<String>,
    /// Opaque cursor from the preceding page.
    pub page_token: Option<String>,
    /// Maximum 100 results per page. Defaults to 20.
    pub page_size: Option<i64>,
}
redacted_debug!(ListTenantAppStatQuery);
impl_resp!(ListTenantAppStatResp, ListTenantAppStatRespData, redacted);

/// Operations for agent artifact.
pub struct AgentArtifactResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for agent attachment.
pub struct AgentAttachmentResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for agent chat.
pub struct AgentChatResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for agent session.
pub struct AgentSessionResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for agent visibility.
pub struct AgentVisibilityResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for tenant app stat.
pub struct TenantAppStatResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V1<'a> {
    /// Access agent artifact operations.
    pub fn agent_artifact(&self) -> AgentArtifactResource<'a> {
        AgentArtifactResource {
            config: self.session.config,
        }
    }

    /// Access agent attachment operations.
    pub fn agent_attachment(&self) -> AgentAttachmentResource<'a> {
        AgentAttachmentResource {
            config: self.session.config,
        }
    }

    /// Access agent chat operations.
    pub fn agent_chat(&self) -> AgentChatResource<'a> {
        AgentChatResource {
            config: self.session.config,
        }
    }

    /// Access agent session operations.
    pub fn agent_session(&self) -> AgentSessionResource<'a> {
        AgentSessionResource {
            config: self.session.config,
        }
    }

    /// Access agent visibility operations.
    pub fn agent_visibility(&self) -> AgentVisibilityResource<'a> {
        AgentVisibilityResource {
            config: self.session.config,
        }
    }

    /// Access tenant app stat operations.
    pub fn tenant_app_stat(&self) -> TenantAppStatResource<'a> {
        TenantAppStatResource {
            config: self.session.config,
        }
    }
}

impl AgentArtifactResource<'_> {
    /// GET `/open-apis/aily/v1/agents/:agent_id/artifacts/:agent_artifact_id`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get(
        &self,
        agent_id: &str,
        agent_artifact_id: &str,
        option: &RequestOption,
    ) -> Result<GetAgentAgentArtifactResp, LarkError> {
        validate_path_id("agent_id", agent_id)?;
        validate_path_id("agent_artifact_id", agent_artifact_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/aily/v1/agents/:agent_id/artifacts/:agent_artifact_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("agent_id", agent_id)
        .path_param("agent_artifact_id", agent_artifact_id)
        .retry_same_request()
        .send_response::<GetAgentAgentArtifactRespData, GetAgentAgentArtifactResp>()
        .await
    }
}

impl AgentAttachmentResource<'_> {
    /// POST `/open-apis/aily/v1/agents/:agent_id/attachments`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        agent_id: &str,
        body: CreateAgentAgentAttachmentReqBody,
        option: &RequestOption,
    ) -> Result<CreateAgentAgentAttachmentResp, LarkError> {
        validate_path_id("agent_id", agent_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        let fields = body.into_fields()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/aily/v1/agents/:agent_id/attachments",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("agent_id", agent_id)
        .without_replay()
        .form_body(fields)
        .file_upload()
        .send_response::<CreateAgentAgentAttachmentRespData, CreateAgentAgentAttachmentResp>()
        .await
    }
}

impl AgentChatResource<'_> {
    /// POST `/open-apis/aily/v1/agents/:agent_id/chats`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    /// Use a non-streaming message to receive the chat and session IDs.
    pub async fn create(
        &self,
        agent_id: &str,
        body: &CreateAgentAgentChatReqBody,
        option: &RequestOption,
    ) -> Result<CreateAgentAgentChatResp, LarkError> {
        validate_path_id("agent_id", agent_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        if body.stream == Some(true) {
            return Err(LarkError::unsupported(
                "stream",
                "the JSON chat method does not support streaming",
            ));
        }
        let Some(message) = &body.user_message else {
            return Err(LarkError::missing_parameter("user_message"));
        };
        if message
            .content
            .as_ref()
            .is_some_and(|items| items.len() > 100)
        {
            return Err(LarkError::out_of_range(
                "user_message.content",
                "user_message.content exceeds 100 elements",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/aily/v1/agents/:agent_id/chats",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("agent_id", agent_id)
        .without_replay()
        .json_body(body)?
        .send_response::<CreateAgentAgentChatRespData, CreateAgentAgentChatResp>()
        .await
    }

    /// GET `/open-apis/aily/v1/agents/:agent_id/chats/:agent_chat_id`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get(
        &self,
        agent_id: &str,
        agent_chat_id: &str,
        option: &RequestOption,
    ) -> Result<GetAgentAgentChatResp, LarkError> {
        validate_path_id("agent_id", agent_id)?;
        validate_path_id("agent_chat_id", agent_chat_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/aily/v1/agents/:agent_id/chats/:agent_chat_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("agent_id", agent_id)
        .path_param("agent_chat_id", agent_chat_id)
        .retry_same_request()
        .send_response::<GetAgentAgentChatRespData, GetAgentAgentChatResp>()
        .await
    }
}

impl AgentSessionResource<'_> {
    /// POST `/open-apis/aily/v1/agents/:agent_id/sessions`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        agent_id: &str,
        body: &CreateAgentAgentChatSessionReqBody,
        option: &RequestOption,
    ) -> Result<CreateAgentAgentChatSessionResp, LarkError> {
        validate_path_id("agent_id", agent_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/aily/v1/agents/:agent_id/sessions",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("agent_id", agent_id)
        .without_replay()
        .json_body(body)?
        .send_response::<CreateAgentAgentChatSessionRespData, CreateAgentAgentChatSessionResp>()
        .await
    }

    /// DELETE `/open-apis/aily/v1/agents/:agent_id/sessions/:agent_chat_session_id`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn delete(
        &self,
        agent_id: &str,
        agent_chat_session_id: &str,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_path_id("agent_id", agent_id)?;
        validate_path_id("agent_chat_session_id", agent_chat_session_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/aily/v1/agents/:agent_id/sessions/:agent_chat_session_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("agent_id", agent_id)
        .path_param("agent_chat_session_id", agent_chat_session_id)
        .without_replay()
        .send_empty()
        .await
    }

    /// GET `/open-apis/aily/v1/agents/:agent_id/sessions/:agent_chat_session_id`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get(
        &self,
        agent_id: &str,
        agent_chat_session_id: &str,
        option: &RequestOption,
    ) -> Result<GetAgentAgentChatSessionResp, LarkError> {
        validate_path_id("agent_id", agent_id)?;
        validate_path_id("agent_chat_session_id", agent_chat_session_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/aily/v1/agents/:agent_id/sessions/:agent_chat_session_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("agent_id", agent_id)
        .path_param("agent_chat_session_id", agent_chat_session_id)
        .retry_same_request()
        .send_response::<GetAgentAgentChatSessionRespData, GetAgentAgentChatSessionResp>()
        .await
    }

    /// GET `/open-apis/aily/v1/agents/:agent_id/sessions`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn list(
        &self,
        agent_id: &str,
        query: &ListAgentAgentChatSessionQuery,
        option: &RequestOption,
    ) -> Result<ListAgentAgentChatSessionResp, LarkError> {
        validate_path_id("agent_id", agent_id)?;
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/aily/v1/agents/:agent_id/sessions",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("agent_id", agent_id)
        .query("page_size", query.page_size)
        .query("page_token", query.page_token.as_deref())
        .retry_same_request()
        .send_response::<ListAgentAgentChatSessionRespData, ListAgentAgentChatSessionResp>()
        .await
    }
}

impl AgentVisibilityResource<'_> {
    /// POST `/open-apis/aily/v1/agents/:agent_id/agent_visibility/check`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn check(
        &self,
        agent_id: &str,
        body: &CheckAgentAgentVisibilityReqBody,
        option: &RequestOption,
    ) -> Result<CheckAgentAgentVisibilityResp, LarkError> {
        validate_path_id("agent_id", agent_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/aily/v1/agents/:agent_id/agent_visibility/check",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("agent_id", agent_id)
        .without_replay()
        .json_body(body)?
        .send_response::<CheckAgentAgentVisibilityRespData, CheckAgentAgentVisibilityResp>()
        .await
    }
}

impl TenantAppStatResource<'_> {
    /// GET `/open-apis/aily/v1/app_stats`. Requires a tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn list(
        &self,
        query: &ListTenantAppStatQuery,
        option: &RequestOption,
    ) -> Result<ListTenantAppStatResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        if query
            .page_size
            .is_some_and(|size| !(1..=100).contains(&size))
        {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 100",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/aily/v1/app_stats",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("start_at", query.start_at.as_deref())
        .query("end_at", query.end_at.as_deref())
        .query("filter_type", query.filter_type.as_deref())
        .query("page_token", query.page_token.as_deref())
        .query("page_size", query.page_size)
        .retry_same_request()
        .send_response::<ListTenantAppStatRespData, ListTenantAppStatResp>()
        .await
    }
}
