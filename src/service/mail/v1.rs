mod mailbox_management;
pub use mailbox_management::{
    AccessibleMailboxesUserMailboxResp, AccessibleMailboxesUserMailboxRespData,
    CreateUserMailboxLabelReqBody, CreateUserMailboxLabelResp, CreateUserMailboxLabelRespData,
    CreateUserMailboxTemplateReqBody, CreateUserMailboxTemplateResp,
    CreateUserMailboxTemplateRespData, EmailInfo, GetSignaturesUserMailboxSettingResp,
    GetSignaturesUserMailboxSettingRespData, GetUserMailboxTemplateResp,
    GetUserMailboxTemplateRespData, LabelInput, ListThreadMessageUserMailboxMessageQuery,
    ListThreadMessageUserMailboxMessageResp, ListThreadMessageUserMailboxMessageRespData,
    ListUserMailboxTemplateResp, ListUserMailboxTemplateRespData, MailHeader, MessageMeta,
    MultiEntityResource, MultiEntitySearchItem, PatchUserMailboxLabelReqBody,
    PatchUserMailboxLabelResp, PatchUserMailboxLabelRespData, ProfileUserMailboxResp,
    ProfileUserMailboxRespData, SearchMultiEntityReqBody, SearchMultiEntityResp,
    SearchMultiEntityRespData, SendAsUserMailboxSettingResp, SendAsUserMailboxSettingRespData,
    Template, TemplateAttachment, UpdateUserMailboxTemplateReqBody, UpdateUserMailboxTemplateResp,
    UpdateUserMailboxTemplateRespData, UserMailboxSignature, UserMailboxSignatureI18nVal,
    UserMailboxSignatureImage, UserMailboxSignatureUsage, UserMailboxTemplateResource,
};

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    EmptyResp, FromV2Response, PageQuery, RestRequest, validate_path_id, validate_user_json,
};

mod attachments;
mod drafts;
mod labels;
mod message_actions;
mod messages;
mod search;
mod senders;
mod sent_messages;
mod settings;

pub use attachments::{
    DownloadUrlUserMailboxTemplateAttachmentResp, DownloadUrlUserMailboxTemplateAttachmentRespData,
    MailAttachmentDownloadFailure, UserMailboxTemplateAttachmentResource,
};
pub use drafts::{
    AutomationSendDisable, ListUserMailboxDraftResp, ListUserMailboxDraftRespData, MailDraft,
    MailDraftActionResp, MailDraftData, MailDraftFormat, MailDraftPages, MailDraftResp,
    MailDraftSendOutcome, MailDraftSendTime, SendUserMailboxDraftResp,
    SendUserMailboxDraftRespData, UserMailboxDraftResource,
};
pub use labels::{
    GetUserMailboxLabelResp, GetUserMailboxLabelRespData, Label, ListUserMailboxLabelResp,
    ListUserMailboxLabelRespData, UserMailboxLabelResource,
};
pub use message_actions::{MailMessageActionResp, MailMessageChanges};
pub use messages::{
    BatchGetUserMailboxMessageReqBody, BatchGetUserMailboxMessageResp,
    BatchGetUserMailboxMessageRespData, GetUserMailboxMessageQuery, ListUserMailboxMessageQuery,
    MailBodyDecodeFailure, MailMessageFormat, SendStatusDetail, SendStatusUserMailboxMessageResp,
    SendStatusUserMailboxMessageRespData,
};
pub use search::{
    MailSearchItem, MailSearchMeta, MailSearchPages, SearchUserMailboxQuery, SearchUserMailboxResp,
    SearchUserMailboxRespData,
};
pub use senders::{
    ListUserSenderIterator, ListUserSenderResp, ListUserSenderRespData, MailSenderBatchData,
    MailSenderBatchResp, UserMailboxSenderResource, UserSenderFailedItem, UserSenderItem,
    UserSenderRecord,
};
pub use sent_messages::{
    GetRecallDetailUserMailboxSentMessageResp, GetRecallDetailUserMailboxSentMessageRespData,
    MailRecallOutcome, RecallDetailItem, RecallUserMailboxSentMessageResp,
    RecallUserMailboxSentMessageRespData, UserMailboxSentMessageResource,
};

pub use settings::{
    MailAutoReplyData, MailAutoReplyImageData, MailAutoReplyImageResp, MailAutoReplyResp,
    MailAutoReplyUpdate, UserMailboxAutoReplyImage, UserMailboxSettingResource,
};

fn personal_mail_request<'a>(
    config: &'a Config,
    method: http::Method,
    path: &'static str,
    mailbox: &str,
    option: &'a RequestOption,
) -> Result<RestRequest<'a>, LarkError> {
    validate_user_json(config, option)?;
    validate_path_id("user_mailbox_id", mailbox)?;
    Ok(
        RestRequest::new(config, method, path, vec![AccessTokenType::User], option)
            .path_param("user_mailbox_id", mailbox),
    )
}

// Mail actions can return an empty object, null or no data field.
// Decode the platform envelope before discarding the action payload.
async fn send_action<R>(request: RestRequest<'_>) -> Result<R, LarkError>
where
    R: FromV2Response<()>,
{
    let (api_resp, code_error, data) = request
        .without_replay()
        .send_v2::<serde::de::IgnoredAny>()
        .await?;
    Ok(R::from_v2_response(api_resp, code_error, data.map(|_| ())))
}

// ── Domain types ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Mailgroup {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailgroup_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct_members_count: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_external_member: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub include_all_company_member: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub who_can_send_mail: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MailgroupMember {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PublicMailbox {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_mailbox_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geo: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PublicMailboxMember {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_: Option<String>,
}

// ── Request body types ──

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateMailgroupReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub who_can_send_mail: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchCreateMailgroupMemberReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<MailgroupMember>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreatePublicMailboxReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub geo: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchDeleteMailgroupMemberReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_id_list: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchCreatePublicMailboxMemberReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<PublicMailboxMember>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchDeletePublicMailboxMemberReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_id_list: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateMailgroupAliasReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_alias: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchCreateMailgroupManagerReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mailgroup_manager_list: Option<Vec<MailgroupManager>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchDeleteMailgroupManagerReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mailgroup_manager_list: Option<Vec<MailgroupManager>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchCreateMailgroupPermissionMemberReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<MailgroupPermissionMember>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchDeleteMailgroupPermissionMemberReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permission_member_id_list: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreatePublicMailboxAliasReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_alias: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct QueryUserReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_list: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateUserMailboxAliasReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub email_alias: Option<String>,
}

// ── Domain types for alias / manager / permission_member resources ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EmailAlias {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_alias: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailgroupManager {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailgroupPermissionMember {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_member_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub type_: Option<String>,
}

// ── Response wrappers ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailgroupData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailgroup: Option<Mailgroup>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailgroupListData {
    #[serde(default)]
    pub items: Vec<Mailgroup>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailgroupMemberData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<MailgroupMember>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailgroupMemberListData {
    #[serde(default)]
    pub items: Vec<MailgroupMember>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PublicMailboxData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_mailbox: Option<PublicMailbox>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PublicMailboxListData {
    #[serde(default)]
    pub items: Vec<PublicMailbox>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PublicMailboxMemberData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<PublicMailboxMember>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PublicMailboxMemberListData {
    #[serde(default)]
    pub items: Vec<PublicMailboxMember>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailgroupPermissionMemberData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_member: Option<MailgroupPermissionMember>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailgroupPermissionMemberListData {
    #[serde(default)]
    pub items: Vec<MailgroupPermissionMember>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailgroupManagerListData {
    #[serde(default)]
    pub items: Vec<MailgroupManager>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

impl_resp!(CreateMailgroupResp, MailgroupData);
impl_resp!(GetMailgroupResp, MailgroupData);
impl_resp!(ListMailgroupResp, MailgroupListData);
impl_resp!(GetMailgroupMemberResp, MailgroupMemberData);
impl_resp!(ListMailgroupMemberResp, MailgroupMemberListData);
impl_resp!(CreatePublicMailboxResp, PublicMailboxData);
impl_resp!(GetPublicMailboxResp, PublicMailboxData);
impl_resp!(ListPublicMailboxResp, PublicMailboxListData);
impl_resp!(ListPublicMailboxMemberResp, PublicMailboxMemberListData);
impl_resp!(GetPublicMailboxMemberResp, PublicMailboxMemberData);
impl_resp!(
    GetMailgroupPermissionMemberResp,
    MailgroupPermissionMemberData
);
impl_resp!(
    ListMailgroupPermissionMemberResp,
    MailgroupPermissionMemberListData
);
impl_resp!(ListMailgroupManagerResp, MailgroupManagerListData);

#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ListMailgroupQuery<'a> {
    pub manager_user_id: Option<&'a str>,
    pub page: PageQuery<'a>,
}

impl<'a> ListMailgroupQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn manager_user_id(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.manager_user_id = value.into();
        self
    }

    pub fn page(mut self, value: PageQuery<'a>) -> Self {
        self.page = value;
        self
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CreateMailgroupQuery<'a> {
    pub body: &'a CreateMailgroupReqBody,
}

impl<'a> CreateMailgroupQuery<'a> {
    pub fn new(body: &'a CreateMailgroupReqBody) -> Self {
        Self { body }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct GetMailgroupQuery<'a> {
    pub mailgroup_id: &'a str,
}

impl<'a> GetMailgroupQuery<'a> {
    pub fn new(mailgroup_id: &'a str) -> Self {
        Self { mailgroup_id }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct MailgroupBodyQuery<'a> {
    pub mailgroup_id: &'a str,
    pub body: &'a CreateMailgroupReqBody,
}

impl<'a> MailgroupBodyQuery<'a> {
    pub fn new(mailgroup_id: &'a str, body: &'a CreateMailgroupReqBody) -> Self {
        Self { mailgroup_id, body }
    }
}

pub type PatchMailgroupQuery<'a> = MailgroupBodyQuery<'a>;
pub type UpdateMailgroupQuery<'a> = MailgroupBodyQuery<'a>;

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ListMailgroupMemberQuery<'a> {
    pub mailgroup_id: &'a str,
    pub user_id_type: Option<&'a str>,
    pub page: PageQuery<'a>,
}

impl<'a> ListMailgroupMemberQuery<'a> {
    pub fn new(mailgroup_id: &'a str) -> Self {
        Self {
            mailgroup_id,
            user_id_type: None,
            page: PageQuery::default(),
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    pub fn page(mut self, value: PageQuery<'a>) -> Self {
        self.page = value;
        self
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CreateMailgroupMemberQuery<'a> {
    pub mailgroup_id: &'a str,
    pub body: &'a MailgroupMember,
    pub user_id_type: Option<&'a str>,
}

impl<'a> CreateMailgroupMemberQuery<'a> {
    pub fn new(mailgroup_id: &'a str, body: &'a MailgroupMember) -> Self {
        Self {
            mailgroup_id,
            body,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct BatchCreateMailgroupMemberQuery<'a> {
    pub mailgroup_id: &'a str,
    pub body: &'a BatchCreateMailgroupMemberReqBody,
    pub user_id_type: Option<&'a str>,
}

impl<'a> BatchCreateMailgroupMemberQuery<'a> {
    pub fn new(mailgroup_id: &'a str, body: &'a BatchCreateMailgroupMemberReqBody) -> Self {
        Self {
            mailgroup_id,
            body,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct BatchDeleteMailgroupMemberQuery<'a> {
    pub mailgroup_id: &'a str,
    pub body: &'a BatchDeleteMailgroupMemberReqBody,
}

impl<'a> BatchDeleteMailgroupMemberQuery<'a> {
    pub fn new(mailgroup_id: &'a str, body: &'a BatchDeleteMailgroupMemberReqBody) -> Self {
        Self { mailgroup_id, body }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct GetMailgroupMemberQuery<'a> {
    pub mailgroup_id: &'a str,
    pub member_id: &'a str,
    pub user_id_type: Option<&'a str>,
}

impl<'a> GetMailgroupMemberQuery<'a> {
    pub fn new(mailgroup_id: &'a str, member_id: &'a str) -> Self {
        Self {
            mailgroup_id,
            member_id,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct ListPublicMailboxQuery<'a> {
    pub page: PageQuery<'a>,
}

impl<'a> ListPublicMailboxQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn page(mut self, value: PageQuery<'a>) -> Self {
        self.page = value;
        self
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CreatePublicMailboxQuery<'a> {
    pub body: &'a CreatePublicMailboxReqBody,
}

impl<'a> CreatePublicMailboxQuery<'a> {
    pub fn new(body: &'a CreatePublicMailboxReqBody) -> Self {
        Self { body }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct GetPublicMailboxQuery<'a> {
    pub public_mailbox_id: &'a str,
}

impl<'a> GetPublicMailboxQuery<'a> {
    pub fn new(public_mailbox_id: &'a str) -> Self {
        Self { public_mailbox_id }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct PublicMailboxBodyQuery<'a> {
    pub public_mailbox_id: &'a str,
    pub body: &'a CreatePublicMailboxReqBody,
}

impl<'a> PublicMailboxBodyQuery<'a> {
    pub fn new(public_mailbox_id: &'a str, body: &'a CreatePublicMailboxReqBody) -> Self {
        Self {
            public_mailbox_id,
            body,
        }
    }
}

pub type PatchPublicMailboxQuery<'a> = PublicMailboxBodyQuery<'a>;
pub type UpdatePublicMailboxQuery<'a> = PublicMailboxBodyQuery<'a>;

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ListPublicMailboxMemberQuery<'a> {
    pub public_mailbox_id: &'a str,
    pub user_id_type: Option<&'a str>,
    pub page: PageQuery<'a>,
}

impl<'a> ListPublicMailboxMemberQuery<'a> {
    pub fn new(public_mailbox_id: &'a str) -> Self {
        Self {
            public_mailbox_id,
            user_id_type: None,
            page: PageQuery::default(),
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    pub fn page(mut self, value: PageQuery<'a>) -> Self {
        self.page = value;
        self
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct CreatePublicMailboxMemberQuery<'a> {
    pub public_mailbox_id: &'a str,
    pub body: &'a PublicMailboxMember,
    pub user_id_type: Option<&'a str>,
}

impl<'a> CreatePublicMailboxMemberQuery<'a> {
    pub fn new(public_mailbox_id: &'a str, body: &'a PublicMailboxMember) -> Self {
        Self {
            public_mailbox_id,
            body,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct BatchCreatePublicMailboxMemberQuery<'a> {
    pub public_mailbox_id: &'a str,
    pub body: &'a BatchCreatePublicMailboxMemberReqBody,
    pub user_id_type: Option<&'a str>,
}

impl<'a> BatchCreatePublicMailboxMemberQuery<'a> {
    pub fn new(
        public_mailbox_id: &'a str,
        body: &'a BatchCreatePublicMailboxMemberReqBody,
    ) -> Self {
        Self {
            public_mailbox_id,
            body,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct BatchDeletePublicMailboxMemberQuery<'a> {
    pub public_mailbox_id: &'a str,
    pub body: &'a BatchDeletePublicMailboxMemberReqBody,
}

impl<'a> BatchDeletePublicMailboxMemberQuery<'a> {
    pub fn new(
        public_mailbox_id: &'a str,
        body: &'a BatchDeletePublicMailboxMemberReqBody,
    ) -> Self {
        Self {
            public_mailbox_id,
            body,
        }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct GetPublicMailboxMemberQuery<'a> {
    pub public_mailbox_id: &'a str,
    pub member_id: &'a str,
    pub user_id_type: Option<&'a str>,
}

impl<'a> GetPublicMailboxMemberQuery<'a> {
    pub fn new(public_mailbox_id: &'a str, member_id: &'a str) -> Self {
        Self {
            public_mailbox_id,
            member_id,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

// ── Generated response data ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GetUserMailboxMessageRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<Message>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GetUserMailboxThreadRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<Thread>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ListUserMailboxThreadRespData {
    #[serde(default)]
    pub items: Vec<Thread>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GetByCardUserMailboxMessageRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_info: Option<UserInfo>,
    #[serde(default)]
    pub message_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ListUserMailboxMessageRespData {
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SendUserMailboxMessageRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
}

redacted_debug!(SendUserMailboxMessageRespData);

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DownloadUrlUserMailboxMessageAttachmentRespData {
    #[serde(default)]
    pub download_urls: Vec<ResponseAttachmentDownloadUrlItem>,
    #[serde(default)]
    pub failed_ids: Vec<String>,
    #[serde(default)]
    pub failed_reasons: Vec<AttachmentDownloadFailedReason>,
}

redacted_debug!(DownloadUrlUserMailboxMessageAttachmentRespData);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateUserMailboxFolderRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<ResponseFolder>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ListUserMailboxFolderRespData {
    #[serde(default)]
    pub items: Vec<ResponseFolder>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateUserMailboxMailContactRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail_contact: Option<ResponseMailContact>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ListUserMailboxMailContactRespData {
    #[serde(default)]
    pub items: Vec<ResponseMailContact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateUserMailboxRuleRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<ResponseRule>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ListUserMailboxRuleRespData {
    #[serde(default)]
    pub items: Vec<ResponseRule>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BatchCreateMailgroupMemberRespData {
    #[serde(default)]
    pub items: Vec<ResponseMailgroupMember>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BatchCreatePublicMailboxMemberRespData {
    #[serde(default)]
    pub items: Vec<ResponsePublicMailboxMember>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateMailgroupAliasRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailgroup_alias: Option<ResponseEmailAlias>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ListMailgroupAliasRespData {
    #[serde(default)]
    pub items: Vec<ResponseEmailAlias>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateMailgroupPermissionMemberRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_member_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BatchCreateMailgroupPermissionMemberRespData {
    #[serde(default)]
    pub items: Vec<ResponseMailgroupPermissionMember>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreatePublicMailboxAliasRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_mailbox_alias: Option<ResponseEmailAlias>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ListPublicMailboxAliasRespData {
    #[serde(default)]
    pub items: Vec<ResponseEmailAlias>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct QueryUserRespData {
    #[serde(default)]
    pub user_list: Vec<User>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CreateUserMailboxAliasRespData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_mailbox_alias: Option<ResponseEmailAlias>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ListUserMailboxAliasRespData {
    #[serde(default)]
    pub items: Vec<ResponseEmailAlias>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SubscriptionUserMailboxEventRespData {
    #[serde(default)]
    pub event_types: Vec<i32>,
}
// ── Generated nested response models ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseAttachment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_inline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cid: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AttachmentDownloadFailedReason {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

redacted_debug!(AttachmentDownloadFailedReason);

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseAttachmentDownloadUrlItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
}

redacted_debug!(ResponseAttachmentDownloadUrlItem);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseEmailAlias {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_alias: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseFolder {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_folder_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_message_count: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_thread_count: Option<i32>,
}

redacted_debug!(ResponseFolder);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseMailAddress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseMailContact {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remark: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseMailgroupMember {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseMailgroupPermissionMember {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_member_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Message {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default)]
    pub to: Vec<ResponseMailAddress>,
    #[serde(default)]
    pub cc: Vec<ResponseMailAddress>,
    #[serde(default)]
    pub bcc: Vec<ResponseMailAddress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_from: Option<ResponseMailAddress>,
    /// Base64URL-encoded HTML. See [`Self::decode_body_html`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_state: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smtp_message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(default)]
    pub attachments: Vec<ResponseAttachment>,
    /// Base64URL-encoded plain text. See [`Self::decode_body_plain_text`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_plain_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    /// Base64URL-encoded preview. See [`Self::decode_body_preview`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_preview: Option<String>,
    #[serde(default)]
    pub label_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub security_level: Option<SecurityLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub references: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_calendar: Option<String>,
    /// Applink.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applink: Option<String>,
}

/// A mail conversation and its messages.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Thread {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_preview: Option<String>,
    #[serde(default)]
    pub messages: Vec<Message>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponsePublicMailboxMember {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<ResponseRuleCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<ResponseRuleAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore_the_rest_of_rules: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_enable: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseRuleAction {
    #[serde(default)]
    pub items: Vec<ResponseRuleActionItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseRuleActionItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseRuleCondition {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_type: Option<i32>,
    #[serde(default)]
    pub items: Vec<ResponseRuleConditionItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ResponseRuleConditionItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SecurityLevel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_risk: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_banner_level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_banner_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_header_from_external: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spam_banner_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spam_user_rule_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spam_banner_info: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct User {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UserInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_mailbox_id: Option<String>,
}
// ── Resources ──

pub struct MailgroupResource<'a> {
    config: &'a Config,
}

impl<'a> MailgroupResource<'a> {
    pub async fn create(
        &self,
        body: &CreateMailgroupReqBody,
        option: &RequestOption,
    ) -> Result<CreateMailgroupResp, LarkError> {
        let query = CreateMailgroupQuery::new(body);
        self.create_by_query(&query, option).await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateMailgroupQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateMailgroupResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/mailgroups",
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<MailgroupData, CreateMailgroupResp>()
        .await
    }

    pub async fn get(
        &self,
        mailgroup_id: &str,
        option: &RequestOption,
    ) -> Result<GetMailgroupResp, LarkError> {
        let query = GetMailgroupQuery::new(mailgroup_id);
        self.get_by_query(&query, option).await
    }

    pub async fn get_by_query(
        &self,
        query: &GetMailgroupQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetMailgroupResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{}", query.mailgroup_id);
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_response::<MailgroupData, GetMailgroupResp>()
        .await
    }

    pub async fn delete(
        &self,
        mailgroup_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn list(
        &self,
        manager_user_id: Option<&str>,
        page_token: Option<&str>,
        page_size: Option<i32>,
        option: &RequestOption,
    ) -> Result<ListMailgroupResp, LarkError> {
        let query = ListMailgroupQuery::new()
            .manager_user_id(manager_user_id)
            .page(PageQuery::from_parts(page_size, page_token));
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListMailgroupQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListMailgroupResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/mailgroups",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("manager_user_id", query.manager_user_id)
        .page_query(query.page)
        .send_response::<MailgroupListData, ListMailgroupResp>()
        .await
    }

    /// PATCH /open-apis/mail/v1/mailgroups/:mailgroup_id
    pub async fn patch(
        &self,
        mailgroup_id: &str,
        body: &CreateMailgroupReqBody,
        option: &RequestOption,
    ) -> Result<GetMailgroupResp, LarkError> {
        let query = PatchMailgroupQuery::new(mailgroup_id, body);
        self.patch_by_query(&query, option).await
    }

    pub async fn patch_by_query(
        &self,
        query: &PatchMailgroupQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetMailgroupResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{}", query.mailgroup_id);
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<MailgroupData, GetMailgroupResp>()
        .await
    }

    /// PUT /open-apis/mail/v1/mailgroups/:mailgroup_id
    pub async fn update(
        &self,
        mailgroup_id: &str,
        body: &CreateMailgroupReqBody,
        option: &RequestOption,
    ) -> Result<GetMailgroupResp, LarkError> {
        let query = UpdateMailgroupQuery::new(mailgroup_id, body);
        self.update_by_query(&query, option).await
    }

    pub async fn update_by_query(
        &self,
        query: &UpdateMailgroupQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetMailgroupResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{}", query.mailgroup_id);
        RestRequest::new(
            self.config,
            http::Method::PUT,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<MailgroupData, GetMailgroupResp>()
        .await
    }
}

pub struct MailgroupMemberResource<'a> {
    config: &'a Config,
}

impl<'a> MailgroupMemberResource<'a> {
    pub async fn create(
        &self,
        mailgroup_id: &str,
        body: &MailgroupMember,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetMailgroupMemberResp, LarkError> {
        let query = CreateMailgroupMemberQuery::new(mailgroup_id, body).user_id_type(user_id_type);
        self.create_by_query(&query, option).await
    }

    pub async fn create_by_query(
        &self,
        query: &CreateMailgroupMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetMailgroupMemberResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/mailgroups/{}/members",
            query.mailgroup_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_response::<MailgroupMemberData, GetMailgroupMemberResp>()
        .await
    }

    pub async fn delete(
        &self,
        mailgroup_id: &str,
        member_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/members/{member_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn list(
        &self,
        mailgroup_id: &str,
        user_id_type: Option<&str>,
        page_token: Option<&str>,
        page_size: Option<i32>,
        option: &RequestOption,
    ) -> Result<ListMailgroupMemberResp, LarkError> {
        let query = ListMailgroupMemberQuery::new(mailgroup_id)
            .user_id_type(user_id_type)
            .page(PageQuery::from_parts(page_size, page_token));
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListMailgroupMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListMailgroupMemberResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/mailgroups/{}/members",
            query.mailgroup_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .page_query(query.page)
        .send_response::<MailgroupMemberListData, ListMailgroupMemberResp>()
        .await
    }

    /// POST /open-apis/mail/v1/mailgroups/:mailgroup_id/members/batch_create
    pub async fn batch_create(
        &self,
        mailgroup_id: &str,
        body: &BatchCreateMailgroupMemberReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<BatchCreateMailgroupMemberResp, LarkError> {
        let query =
            BatchCreateMailgroupMemberQuery::new(mailgroup_id, body).user_id_type(user_id_type);
        self.batch_create_by_query(&query, option).await
    }

    pub async fn batch_create_by_query(
        &self,
        query: &BatchCreateMailgroupMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchCreateMailgroupMemberResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/mailgroups/{}/members/batch_create",
            query.mailgroup_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_v2_response::<BatchCreateMailgroupMemberRespData, BatchCreateMailgroupMemberResp>()
        .await
    }

    /// DELETE /open-apis/mail/v1/mailgroups/:mailgroup_id/members/batch_delete
    pub async fn batch_delete(
        &self,
        mailgroup_id: &str,
        body: &BatchDeleteMailgroupMemberReqBody,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let query = BatchDeleteMailgroupMemberQuery::new(mailgroup_id, body);
        self.batch_delete_by_query(&query, option).await
    }

    pub async fn batch_delete_by_query(
        &self,
        query: &BatchDeleteMailgroupMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/mailgroups/{}/members/batch_delete",
            query.mailgroup_id
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_empty()
        .await
    }

    /// GET /open-apis/mail/v1/mailgroups/:mailgroup_id/members/:member_id
    pub async fn get(
        &self,
        mailgroup_id: &str,
        member_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetMailgroupMemberResp, LarkError> {
        let query =
            GetMailgroupMemberQuery::new(mailgroup_id, member_id).user_id_type(user_id_type);
        self.get_by_query(&query, option).await
    }

    pub async fn get_by_query(
        &self,
        query: &GetMailgroupMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetMailgroupMemberResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/mailgroups/{}/members/{}",
            query.mailgroup_id, query.member_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .send_response::<MailgroupMemberData, GetMailgroupMemberResp>()
        .await
    }
}

pub struct PublicMailboxResource<'a> {
    config: &'a Config,
}

impl<'a> PublicMailboxResource<'a> {
    pub async fn create(
        &self,
        body: &CreatePublicMailboxReqBody,
        option: &RequestOption,
    ) -> Result<CreatePublicMailboxResp, LarkError> {
        let query = CreatePublicMailboxQuery::new(body);
        self.create_by_query(&query, option).await
    }

    pub async fn create_by_query(
        &self,
        query: &CreatePublicMailboxQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreatePublicMailboxResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/public_mailboxes",
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<PublicMailboxData, CreatePublicMailboxResp>()
        .await
    }

    pub async fn get(
        &self,
        public_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<GetPublicMailboxResp, LarkError> {
        let query = GetPublicMailboxQuery::new(public_mailbox_id);
        self.get_by_query(&query, option).await
    }

    pub async fn get_by_query(
        &self,
        query: &GetPublicMailboxQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetPublicMailboxResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/public_mailboxes/{}",
            query.public_mailbox_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_response::<PublicMailboxData, GetPublicMailboxResp>()
        .await
    }

    pub async fn delete(
        &self,
        public_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/mail/v1/public_mailboxes/{public_mailbox_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn list(
        &self,
        page_token: Option<&str>,
        page_size: Option<i32>,
        option: &RequestOption,
    ) -> Result<ListPublicMailboxResp, LarkError> {
        let query =
            ListPublicMailboxQuery::new().page(PageQuery::from_parts(page_size, page_token));
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListPublicMailboxQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListPublicMailboxResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/public_mailboxes",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .send_response::<PublicMailboxListData, ListPublicMailboxResp>()
        .await
    }

    /// PATCH /open-apis/mail/v1/public_mailboxes/:public_mailbox_id
    pub async fn patch(
        &self,
        public_mailbox_id: &str,
        body: &CreatePublicMailboxReqBody,
        option: &RequestOption,
    ) -> Result<GetPublicMailboxResp, LarkError> {
        let query = PatchPublicMailboxQuery::new(public_mailbox_id, body);
        self.patch_by_query(&query, option).await
    }

    pub async fn patch_by_query(
        &self,
        query: &PatchPublicMailboxQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetPublicMailboxResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/public_mailboxes/{}",
            query.public_mailbox_id
        );
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<PublicMailboxData, GetPublicMailboxResp>()
        .await
    }

    /// DELETE /open-apis/mail/v1/public_mailboxes/:public_mailbox_id/remove_to_recycle_bin
    pub async fn remove_to_recycle_bin(
        &self,
        public_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/public_mailboxes/{public_mailbox_id}/remove_to_recycle_bin"
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    /// PUT /open-apis/mail/v1/public_mailboxes/:public_mailbox_id
    pub async fn update(
        &self,
        public_mailbox_id: &str,
        body: &CreatePublicMailboxReqBody,
        option: &RequestOption,
    ) -> Result<GetPublicMailboxResp, LarkError> {
        let query = UpdatePublicMailboxQuery::new(public_mailbox_id, body);
        self.update_by_query(&query, option).await
    }

    pub async fn update_by_query(
        &self,
        query: &UpdatePublicMailboxQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetPublicMailboxResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/public_mailboxes/{}",
            query.public_mailbox_id
        );
        RestRequest::new(
            self.config,
            http::Method::PUT,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_response::<PublicMailboxData, GetPublicMailboxResp>()
        .await
    }
}

pub struct PublicMailboxMemberResource<'a> {
    config: &'a Config,
}

impl<'a> PublicMailboxMemberResource<'a> {
    pub async fn create(
        &self,
        public_mailbox_id: &str,
        body: &PublicMailboxMember,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let query =
            CreatePublicMailboxMemberQuery::new(public_mailbox_id, body).user_id_type(user_id_type);
        self.create_by_query(&query, option).await
    }

    pub async fn create_by_query(
        &self,
        query: &CreatePublicMailboxMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/public_mailboxes/{}/members",
            query.public_mailbox_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_empty()
        .await
    }

    pub async fn delete(
        &self,
        public_mailbox_id: &str,
        member_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path =
            format!("/open-apis/mail/v1/public_mailboxes/{public_mailbox_id}/members/{member_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn list(
        &self,
        public_mailbox_id: &str,
        user_id_type: Option<&str>,
        page_token: Option<&str>,
        page_size: Option<i32>,
        option: &RequestOption,
    ) -> Result<ListPublicMailboxMemberResp, LarkError> {
        let query = ListPublicMailboxMemberQuery::new(public_mailbox_id)
            .user_id_type(user_id_type)
            .page(PageQuery::from_parts(page_size, page_token));
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListPublicMailboxMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListPublicMailboxMemberResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/public_mailboxes/{}/members",
            query.public_mailbox_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .page_query(query.page)
        .send_response::<PublicMailboxMemberListData, ListPublicMailboxMemberResp>()
        .await
    }

    /// POST /open-apis/mail/v1/public_mailboxes/:public_mailbox_id/members/batch_create
    pub async fn batch_create(
        &self,
        public_mailbox_id: &str,
        body: &BatchCreatePublicMailboxMemberReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<BatchCreatePublicMailboxMemberResp, LarkError> {
        let query = BatchCreatePublicMailboxMemberQuery::new(public_mailbox_id, body)
            .user_id_type(user_id_type);
        self.batch_create_by_query(&query, option).await
    }

    pub async fn batch_create_by_query(
        &self,
        query: &BatchCreatePublicMailboxMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchCreatePublicMailboxMemberResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/public_mailboxes/{}/members/batch_create",
            query.public_mailbox_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_v2_response::<BatchCreatePublicMailboxMemberRespData, BatchCreatePublicMailboxMemberResp>()
        .await
    }

    /// DELETE /open-apis/mail/v1/public_mailboxes/:public_mailbox_id/members/batch_delete
    pub async fn batch_delete(
        &self,
        public_mailbox_id: &str,
        body: &BatchDeletePublicMailboxMemberReqBody,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let query = BatchDeletePublicMailboxMemberQuery::new(public_mailbox_id, body);
        self.batch_delete_by_query(&query, option).await
    }

    pub async fn batch_delete_by_query(
        &self,
        query: &BatchDeletePublicMailboxMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/public_mailboxes/{}/members/batch_delete",
            query.public_mailbox_id
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(query.body)?
        .send_empty()
        .await
    }

    /// POST /open-apis/mail/v1/public_mailboxes/:public_mailbox_id/members/clear
    pub async fn clear(
        &self,
        public_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/mail/v1/public_mailboxes/{public_mailbox_id}/members/clear");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    /// GET /open-apis/mail/v1/public_mailboxes/:public_mailbox_id/members/:member_id
    pub async fn get(
        &self,
        public_mailbox_id: &str,
        member_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetPublicMailboxMemberResp, LarkError> {
        let query = GetPublicMailboxMemberQuery::new(public_mailbox_id, member_id)
            .user_id_type(user_id_type);
        self.get_by_query(&query, option).await
    }

    pub async fn get_by_query(
        &self,
        query: &GetPublicMailboxMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetPublicMailboxMemberResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/public_mailboxes/{}/members/{}",
            query.public_mailbox_id, query.member_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .send_response::<PublicMailboxMemberData, GetPublicMailboxMemberResp>()
        .await
    }
}

// ── Helpers for newer resources (use Option<CodeError> pattern) ──

// ── Domain types for new resources ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailAddress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Attachment {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_inline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cid: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AttachmentDownloadUrlItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailMessage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<Vec<MailAddress>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cc: Option<Vec<MailAddress>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bcc: Option<Vec<MailAddress>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_from: Option<MailAddress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_html: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub internal_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_state: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub smtp_message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_plain_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<Attachment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Folder {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_folder_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_message_count: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_thread_count: Option<i32>,
}

redacted_debug!(Folder);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MailContact {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mail_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remark: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RuleConditionItem {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub type_: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operator: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RuleCondition {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_type: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<RuleConditionItem>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RuleActionItem {
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub type_: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RuleAction {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<RuleActionItem>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Rule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<RuleCondition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<RuleAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore_the_rest_of_rules: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_enable: Option<bool>,
}

// ── Request body types for new resources ──

#[derive(Clone, Default, Serialize)]
pub struct SendUserMailboxMessageReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Vec<MailAddress>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cc: Option<Vec<MailAddress>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bcc: Option<Vec<MailAddress>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_plain_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<Attachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dedupe_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head_from: Option<MailAddress>,
    /// EML headers to include in the outgoing message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub headers: Option<MailHeader>,
}

redacted_debug!(SendUserMailboxMessageReqBody);

#[derive(Debug, Clone, Default, Serialize)]
pub struct ReorderUserMailboxRuleReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_ids: Option<Vec<String>>,
}

/// Changes labels or the folder for a batch of mail conversations.
#[derive(Clone, Default, Serialize)]
pub struct BatchModifyUserMailboxThreadReqBody {
    pub thread_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add_label_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remove_label_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add_folder: Option<String>,
}

/// Moves a batch of mail conversations to Trash.
#[derive(Clone, Default, Serialize)]
pub struct BatchTrashUserMailboxThreadReqBody {
    pub thread_ids: Vec<String>,
}

// ── Response types for new resources ──

impl_resp_v2!(
    GetUserMailboxMessageResp,
    GetUserMailboxMessageRespData,
    redacted
);
impl_resp_v2!(GetUserMailboxThreadResp, GetUserMailboxThreadRespData);
impl_resp_v2!(ListUserMailboxThreadResp, ListUserMailboxThreadRespData);
impl_resp_v2!(MailThreadActionResp, (), redacted);
redacted_debug!(BatchModifyUserMailboxThreadReqBody);
impl_resp_v2!(BatchModifyUserMailboxThreadResp, (), redacted);
redacted_debug!(BatchTrashUserMailboxThreadReqBody);
impl_resp_v2!(BatchTrashUserMailboxThreadResp, (), redacted);
impl_resp_v2!(
    GetByCardUserMailboxMessageResp,
    GetByCardUserMailboxMessageRespData
);
impl_resp_v2!(
    ListUserMailboxMessageResp,
    ListUserMailboxMessageRespData,
    redacted
);
impl_resp_v2!(
    SendUserMailboxMessageResp,
    SendUserMailboxMessageRespData,
    redacted
);
impl_resp_v2!(
    DownloadUrlUserMailboxMessageAttachmentResp,
    DownloadUrlUserMailboxMessageAttachmentRespData,
    redacted
);
impl_resp_v2!(
    CreateUserMailboxFolderResp,
    CreateUserMailboxFolderRespData,
    redacted
);
impl_resp_v2!(DeleteUserMailboxFolderResp, (), redacted);
impl_resp_v2!(
    ListUserMailboxFolderResp,
    ListUserMailboxFolderRespData,
    redacted
);
impl_resp_v2!(PatchUserMailboxFolderResp, (), redacted);
impl_resp_v2!(
    CreateUserMailboxMailContactResp,
    CreateUserMailboxMailContactRespData
);
impl_resp_v2!(DeleteUserMailboxMailContactResp, ());
impl_resp_v2!(
    ListUserMailboxMailContactResp,
    ListUserMailboxMailContactRespData
);
impl_resp_v2!(PatchUserMailboxMailContactResp, ());
impl_resp_v2!(CreateUserMailboxRuleResp, CreateUserMailboxRuleRespData);
impl_resp_v2!(DeleteUserMailboxRuleResp, ());
impl_resp_v2!(ListUserMailboxRuleResp, ListUserMailboxRuleRespData);
impl_resp_v2!(ReorderUserMailboxRuleResp, ());
impl_resp_v2!(UpdateUserMailboxRuleResp, ());
impl_resp_v2!(
    BatchCreateMailgroupMemberResp,
    BatchCreateMailgroupMemberRespData
);
impl_resp_v2!(
    BatchCreatePublicMailboxMemberResp,
    BatchCreatePublicMailboxMemberRespData
);
impl_resp_v2!(CreateMailgroupAliasResp, CreateMailgroupAliasRespData);
impl_resp_v2!(ListMailgroupAliasResp, ListMailgroupAliasRespData);
impl_resp_v2!(BatchCreateMailgroupManagerResp, ());
impl_resp_v2!(
    CreateMailgroupPermissionMemberResp,
    CreateMailgroupPermissionMemberRespData
);
impl_resp_v2!(
    BatchCreateMailgroupPermissionMemberResp,
    BatchCreateMailgroupPermissionMemberRespData
);
impl_resp_v2!(
    CreatePublicMailboxAliasResp,
    CreatePublicMailboxAliasRespData
);
impl_resp_v2!(ListPublicMailboxAliasResp, ListPublicMailboxAliasRespData);
impl_resp_v2!(QueryUserResp, QueryUserRespData);
impl_resp_v2!(DeleteUserMailboxResp, ());
impl_resp_v2!(CreateUserMailboxAliasResp, CreateUserMailboxAliasRespData);
impl_resp_v2!(ListUserMailboxAliasResp, ListUserMailboxAliasRespData);
impl_resp_v2!(DeleteUserMailboxAliasResp, ());
impl_resp_v2!(SubscribeUserMailboxEventResp, ());
impl_resp_v2!(
    SubscriptionUserMailboxEventResp,
    SubscriptionUserMailboxEventRespData
);
impl_resp_v2!(UnsubscribeUserMailboxEventResp, ());

// ── UserMailboxThread query types ──

/// Parameters for listing mail conversations in a user mailbox.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ListUserMailboxThreadQuery<'a> {
    pub user_mailbox_id: &'a str,
    pub page: PageQuery<'a>,
    pub folder_id: Option<&'a str>,
    pub only_unread: Option<bool>,
    pub label_id: Option<&'a str>,
}

impl<'a> ListUserMailboxThreadQuery<'a> {
    pub fn new(user_mailbox_id: &'a str) -> Self {
        Self {
            user_mailbox_id,
            page: PageQuery::default(),
            folder_id: None,
            only_unread: None,
            label_id: None,
        }
    }

    pub fn page(mut self, value: PageQuery<'a>) -> Self {
        self.page = value;
        self
    }

    pub fn folder_id(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.folder_id = value.into();
        self
    }

    pub fn only_unread(mut self, value: impl Into<Option<bool>>) -> Self {
        self.only_unread = value.into();
        self
    }

    pub fn label_id(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.label_id = value.into();
        self
    }
}

/// Parameters for reading one mail conversation.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct GetUserMailboxThreadQuery<'a> {
    pub user_mailbox_id: &'a str,
    pub thread_id: &'a str,
    pub format: Option<&'a str>,
    pub include_spam_trash: Option<bool>,
}

impl<'a> GetUserMailboxThreadQuery<'a> {
    pub fn new(user_mailbox_id: &'a str, thread_id: &'a str) -> Self {
        Self {
            user_mailbox_id,
            thread_id,
            format: None,
            include_spam_trash: None,
        }
    }

    pub fn format(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.format = value.into();
        self
    }

    pub fn include_spam_trash(mut self, value: impl Into<Option<bool>>) -> Self {
        self.include_spam_trash = value.into();
        self
    }
}

// ── UserMailboxMessage resource ──

pub struct UserMailboxMessageResource<'a> {
    config: &'a Config,
}

impl UserMailboxMessageResource<'_> {
    /// GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id
    pub async fn get(
        &self,
        user_mailbox_id: &str,
        message_id: &str,
        option: &RequestOption,
    ) -> Result<GetUserMailboxMessageResp, LarkError> {
        self.get_by_query(
            &GetUserMailboxMessageQuery::new(user_mailbox_id, message_id),
            option,
        )
        .await
    }

    /// GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/get_by_card
    pub async fn get_by_card(
        &self,
        user_mailbox_id: &str,
        card_id: Option<&str>,
        owner_id: Option<&str>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetByCardUserMailboxMessageResp, LarkError> {
        let path =
            format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/messages/get_by_card");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("card_id", card_id)
        .query("owner_id", owner_id)
        .query("user_id_type", user_id_type)
        .send_v2_response::<GetByCardUserMailboxMessageRespData, GetByCardUserMailboxMessageResp>()
        .await
    }

    /// GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages
    pub async fn list(
        &self,
        user_mailbox_id: &str,
        page_size: Option<i32>,
        page_token: Option<&str>,
        folder_id: Option<&str>,
        only_unread: Option<bool>,
        option: &RequestOption,
    ) -> Result<ListUserMailboxMessageResp, LarkError> {
        let query = ListUserMailboxMessageQuery::new(user_mailbox_id)
            .page(PageQuery::from_parts(page_size, page_token))
            .folder_id(folder_id)
            .only_unread(only_unread);
        self.list_by_query(&query, option).await
    }

    /// Send once with a user token and `mail:user_mailbox.message:send`.
    /// Serialize sends for each user. A timeout can leave delivery uncertain,
    /// so even a request with a `dedupe_key` is never retried or redirected.
    /// Query [Self::send_status] explicitly with the returned message ID.
    pub async fn send(
        &self,
        user_mailbox_id: &str,
        body: &SendUserMailboxMessageReqBody,
        option: &RequestOption,
    ) -> Result<SendUserMailboxMessageResp, LarkError> {
        validate_path_id("user_mailbox_id", user_mailbox_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/send",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<SendUserMailboxMessageRespData, SendUserMailboxMessageResp>()
        .await
    }
}

// ── UserMailboxThread resource ──

pub struct UserMailboxThreadResource<'a> {
    config: &'a Config,
}

impl UserMailboxThreadResource<'_> {
    /// GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads
    pub async fn list(
        &self,
        query: &ListUserMailboxThreadQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListUserMailboxThreadResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", query.user_mailbox_id)
        .page_query(query.page)
        .query("folder_id", query.folder_id)
        .query("only_unread", query.only_unread)
        .query("label_id", query.label_id)
        .send_v2_response::<ListUserMailboxThreadRespData, ListUserMailboxThreadResp>()
        .await
    }

    /// GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/:thread_id
    pub async fn get(
        &self,
        query: &GetUserMailboxThreadQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetUserMailboxThreadResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/:thread_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", query.user_mailbox_id)
        .path_param("thread_id", query.thread_id)
        .query("format", query.format)
        .query("include_spam_trash", query.include_spam_trash)
        .send_v2_response::<GetUserMailboxThreadRespData, GetUserMailboxThreadResp>()
        .await
    }

    /// Change labels or move a whole conversation with `mail:user_mailbox.message:modify`.
    /// Use a mailbox address with a user or tenant token, or `me` with a user
    /// token. Sends once without retries or redirects.
    pub async fn modify(
        &self,
        mailbox: &str,
        thread_id: &str,
        changes: &MailMessageChanges<'_>,
        option: &RequestOption,
    ) -> Result<MailThreadActionResp, LarkError> {
        messages::validate_mailbox(self.config, mailbox, option)?;
        validate_path_id("thread_id", thread_id)?;
        changes.validate()?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/:thread_id/modify",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .path_param("thread_id", thread_id)
        .json_body(changes)?;
        send_action(request).await
    }

    /// Move a whole conversation to Trash with the credentials and scope of
    /// [Self::modify]. Sends once without retries or redirects.
    pub async fn trash(
        &self,
        mailbox: &str,
        thread_id: &str,
        option: &RequestOption,
    ) -> Result<MailThreadActionResp, LarkError> {
        messages::validate_mailbox(self.config, mailbox, option)?;
        validate_path_id("thread_id", thread_id)?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/:thread_id/trash",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .path_param("thread_id", thread_id);
        send_action(request).await
    }

    /// POST /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/batch_modify
    ///
    /// Requires a user or tenant token with `mail:user_mailbox.message:modify`.
    /// Sends one batch without retries or redirects.
    pub async fn batch_modify(
        &self,
        user_mailbox_id: &str,
        body: &BatchModifyUserMailboxThreadReqBody,
        option: &RequestOption,
    ) -> Result<BatchModifyUserMailboxThreadResp, LarkError> {
        messages::validate_mailbox(self.config, user_mailbox_id, option)?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/batch_modify",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .json_body(body)?;
        send_action(request).await
    }

    /// POST /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/batch_trash
    ///
    /// Requires a user or tenant token with `mail:user_mailbox.message:modify`.
    /// Sends one batch without retries or redirects.
    pub async fn batch_trash(
        &self,
        user_mailbox_id: &str,
        body: &BatchTrashUserMailboxThreadReqBody,
        option: &RequestOption,
    ) -> Result<BatchTrashUserMailboxThreadResp, LarkError> {
        messages::validate_mailbox(self.config, user_mailbox_id, option)?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/batch_trash",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .json_body(body)?;
        send_action(request).await
    }
}

// ── UserMailboxMessageAttachment resource ──

pub struct UserMailboxMessageAttachmentResource<'a> {
    config: &'a Config,
}

// ── UserMailboxFolder resource ──

/// Folder metadata returned by a lookup.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct GetUserMailboxFolderRespData {
    /// Folder hierarchy, type and unread counts.
    pub folder: Option<ResponseFolder>,
}
redacted_debug!(GetUserMailboxFolderRespData);
impl_resp_v2!(
    GetUserMailboxFolderResp,
    GetUserMailboxFolderRespData,
    redacted
);

/// Manage folders with a user or tenant token. Pass the original mailbox
/// address or use `me` with a user token. The SDK encodes each ID once.
pub struct UserMailboxFolderResource<'a> {
    config: &'a Config,
}

impl UserMailboxFolderResource<'_> {
    /// Read a folder by its original ID with `mail:user_mailbox.folder:read` or
    /// `mail:user_mailbox.folder:write`. Only users can select `me`. Standard GET retries apply.
    pub async fn get(
        &self,
        mailbox: &str,
        folder_id: &str,
        option: &RequestOption,
    ) -> Result<GetUserMailboxFolderResp, LarkError> {
        messages::validate_mailbox(self.config, mailbox, option)?;
        validate_path_id("folder_id", folder_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/folders/:folder_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .path_param("folder_id", folder_id)
        .send_v2_response::<GetUserMailboxFolderRespData, GetUserMailboxFolderResp>()
        .await
    }

    /// Create a folder with `mail:user_mailbox.folder:write`. Sends once without
    /// retries or redirects. Check the mailbox before resubmitting after a timeout.
    pub async fn create(
        &self,
        user_mailbox_id: &str,
        body: &Folder,
        option: &RequestOption,
    ) -> Result<CreateUserMailboxFolderResp, LarkError> {
        messages::validate_mailbox(self.config, user_mailbox_id, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/folders",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<CreateUserMailboxFolderRespData, CreateUserMailboxFolderResp>()
        .await
    }

    /// Delete a folder by its original ID with `mail:user_mailbox.folder:write`.
    pub async fn delete(
        &self,
        user_mailbox_id: &str,
        folder_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteUserMailboxFolderResp, LarkError> {
        messages::validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("folder_id", folder_id)?;
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/folders/:folder_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("folder_id", folder_id)
        .send_v2_response::<(), DeleteUserMailboxFolderResp>()
        .await
    }

    /// List folders with the configured retry policy. Omit the filter to use
    /// the platform default or pass 1 for system folders or 2 for user folders.
    pub async fn list(
        &self,
        user_mailbox_id: &str,
        folder_type: Option<i32>,
        option: &RequestOption,
    ) -> Result<ListUserMailboxFolderResp, LarkError> {
        messages::validate_mailbox(self.config, user_mailbox_id, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/folders",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .query("folder_type", folder_type)
        .send_v2_response::<ListUserMailboxFolderRespData, ListUserMailboxFolderResp>()
        .await
    }

    /// Update a folder by its original ID with `mail:user_mailbox.folder:write`.
    pub async fn patch(
        &self,
        user_mailbox_id: &str,
        folder_id: &str,
        body: &Folder,
        option: &RequestOption,
    ) -> Result<PatchUserMailboxFolderResp, LarkError> {
        messages::validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("folder_id", folder_id)?;
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/folders/:folder_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("folder_id", folder_id)
        .json_body(body)?
        .send_v2_response::<(), PatchUserMailboxFolderResp>()
        .await
    }
}

// ── UserMailboxMailContact resource ──

pub struct UserMailboxMailContactResource<'a> {
    config: &'a Config,
}

impl UserMailboxMailContactResource<'_> {
    /// POST /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/mail_contacts
    pub async fn create(
        &self,
        user_mailbox_id: &str,
        body: &MailContact,
        option: &RequestOption,
    ) -> Result<CreateUserMailboxMailContactResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/mail_contacts");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_v2_response::<CreateUserMailboxMailContactRespData, CreateUserMailboxMailContactResp>(
        )
        .await
    }

    /// DELETE /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/mail_contacts/:mail_contact_id
    pub async fn delete(
        &self,
        user_mailbox_id: &str,
        mail_contact_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteUserMailboxMailContactResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/mail_contacts/{mail_contact_id}"
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_v2_response::<(), DeleteUserMailboxMailContactResp>()
        .await
    }

    /// GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/mail_contacts
    pub async fn list(
        &self,
        user_mailbox_id: &str,
        page_size: Option<i32>,
        page_token: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListUserMailboxMailContactResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/mail_contacts");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("page_size", page_size)
        .query("page_token", page_token)
        .send_v2_response::<ListUserMailboxMailContactRespData, ListUserMailboxMailContactResp>()
        .await
    }

    /// PATCH /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/mail_contacts/:mail_contact_id
    pub async fn patch(
        &self,
        user_mailbox_id: &str,
        mail_contact_id: &str,
        body: &MailContact,
        option: &RequestOption,
    ) -> Result<PatchUserMailboxMailContactResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/mail_contacts/{mail_contact_id}"
        );
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_v2_response::<(), PatchUserMailboxMailContactResp>()
        .await
    }
}

// ── UserMailboxRule resource ──

pub struct UserMailboxRuleResource<'a> {
    config: &'a Config,
}

impl UserMailboxRuleResource<'_> {
    /// POST /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/rules
    pub async fn create(
        &self,
        user_mailbox_id: &str,
        body: &Rule,
        option: &RequestOption,
    ) -> Result<CreateUserMailboxRuleResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/rules");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_v2_response::<CreateUserMailboxRuleRespData, CreateUserMailboxRuleResp>()
        .await
    }

    /// DELETE /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/rules/:rule_id
    pub async fn delete(
        &self,
        user_mailbox_id: &str,
        rule_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteUserMailboxRuleResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/rules/{rule_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_v2_response::<(), DeleteUserMailboxRuleResp>()
        .await
    }

    /// GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/rules
    pub async fn list(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<ListUserMailboxRuleResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/rules");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_v2_response::<ListUserMailboxRuleRespData, ListUserMailboxRuleResp>()
        .await
    }

    /// POST /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/rules/reorder
    pub async fn reorder(
        &self,
        user_mailbox_id: &str,
        body: &ReorderUserMailboxRuleReqBody,
        option: &RequestOption,
    ) -> Result<ReorderUserMailboxRuleResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/rules/reorder");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_v2_response::<(), ReorderUserMailboxRuleResp>()
        .await
    }

    /// PUT /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/rules/:rule_id
    pub async fn update(
        &self,
        user_mailbox_id: &str,
        rule_id: &str,
        body: &Rule,
        option: &RequestOption,
    ) -> Result<UpdateUserMailboxRuleResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/rules/{rule_id}");
        RestRequest::new(
            self.config,
            http::Method::PUT,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_v2_response::<(), UpdateUserMailboxRuleResp>()
        .await
    }
}

// ── MailgroupAlias resource ──

pub struct MailgroupAliasResource<'a> {
    config: &'a Config,
}

impl MailgroupAliasResource<'_> {
    /// POST /open-apis/mail/v1/mailgroups/:mailgroup_id/aliases
    pub async fn create(
        &self,
        mailgroup_id: &str,
        body: &CreateMailgroupAliasReqBody,
        option: &RequestOption,
    ) -> Result<CreateMailgroupAliasResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/aliases");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(body)?
        .send_v2_response::<CreateMailgroupAliasRespData, CreateMailgroupAliasResp>()
        .await
    }

    /// DELETE /open-apis/mail/v1/mailgroups/:mailgroup_id/aliases/:alias_id
    pub async fn delete(
        &self,
        mailgroup_id: &str,
        alias_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/aliases/{alias_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    /// GET /open-apis/mail/v1/mailgroups/:mailgroup_id/aliases
    pub async fn list(
        &self,
        mailgroup_id: &str,
        option: &RequestOption,
    ) -> Result<ListMailgroupAliasResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/aliases");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_v2_response::<ListMailgroupAliasRespData, ListMailgroupAliasResp>()
        .await
    }
}

// ── MailgroupManager resource ──

pub struct MailgroupManagerResource<'a> {
    config: &'a Config,
}

impl MailgroupManagerResource<'_> {
    /// POST /open-apis/mail/v1/mailgroups/:mailgroup_id/managers/batch_create
    pub async fn batch_create(
        &self,
        mailgroup_id: &str,
        body: &BatchCreateMailgroupManagerReqBody,
        option: &RequestOption,
    ) -> Result<BatchCreateMailgroupManagerResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/managers/batch_create");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(body)?
        .send_v2_response::<(), BatchCreateMailgroupManagerResp>()
        .await
    }

    /// POST /open-apis/mail/v1/mailgroups/:mailgroup_id/managers/batch_delete
    pub async fn batch_delete(
        &self,
        mailgroup_id: &str,
        body: &BatchDeleteMailgroupManagerReqBody,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/managers/batch_delete");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(body)?
        .send_empty()
        .await
    }

    /// GET /open-apis/mail/v1/mailgroups/:mailgroup_id/managers
    pub async fn list(
        &self,
        mailgroup_id: &str,
        page_token: Option<&str>,
        page_size: Option<i32>,
        option: &RequestOption,
    ) -> Result<ListMailgroupManagerResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/managers");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("page_token", page_token)
        .query("page_size", page_size)
        .send_response::<MailgroupManagerListData, ListMailgroupManagerResp>()
        .await
    }
}

// ── MailgroupPermissionMember resource ──

pub struct MailgroupPermissionMemberResource<'a> {
    config: &'a Config,
}

impl MailgroupPermissionMemberResource<'_> {
    /// POST /open-apis/mail/v1/mailgroups/:mailgroup_id/permission_members
    pub async fn create(
        &self,
        mailgroup_id: &str,
        body: &MailgroupPermissionMember,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateMailgroupPermissionMemberResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/permission_members");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .json_body(body)?
        .send_v2_response::<CreateMailgroupPermissionMemberRespData, CreateMailgroupPermissionMemberResp>()
        .await
    }

    /// DELETE /open-apis/mail/v1/mailgroups/:mailgroup_id/permission_members/:permission_member_id
    pub async fn delete(
        &self,
        mailgroup_id: &str,
        permission_member_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/mailgroups/{mailgroup_id}/permission_members/{permission_member_id}"
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    /// GET /open-apis/mail/v1/mailgroups/:mailgroup_id/permission_members/:permission_member_id
    pub async fn get(
        &self,
        mailgroup_id: &str,
        permission_member_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetMailgroupPermissionMemberResp, LarkError> {
        let path = format!(
            "/open-apis/mail/v1/mailgroups/{mailgroup_id}/permission_members/{permission_member_id}"
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .send_response::<MailgroupPermissionMemberData, GetMailgroupPermissionMemberResp>()
        .await
    }

    /// GET /open-apis/mail/v1/mailgroups/:mailgroup_id/permission_members
    pub async fn list(
        &self,
        mailgroup_id: &str,
        user_id_type: Option<&str>,
        page_token: Option<&str>,
        page_size: Option<i32>,
        option: &RequestOption,
    ) -> Result<ListMailgroupPermissionMemberResp, LarkError> {
        let path = format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/permission_members");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .query("page_token", page_token)
        .query("page_size", page_size)
        .send_response::<MailgroupPermissionMemberListData, ListMailgroupPermissionMemberResp>()
        .await
    }

    /// POST /open-apis/mail/v1/mailgroups/:mailgroup_id/permission_members/batch_create
    pub async fn batch_create(
        &self,
        mailgroup_id: &str,
        body: &BatchCreateMailgroupPermissionMemberReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<BatchCreateMailgroupPermissionMemberResp, LarkError> {
        let path =
            format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/permission_members/batch_create");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .json_body(body)?
        .send_v2_response::<BatchCreateMailgroupPermissionMemberRespData, BatchCreateMailgroupPermissionMemberResp>()
        .await
    }

    /// DELETE /open-apis/mail/v1/mailgroups/:mailgroup_id/permission_members/batch_delete
    pub async fn batch_delete(
        &self,
        mailgroup_id: &str,
        body: &BatchDeleteMailgroupPermissionMemberReqBody,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path =
            format!("/open-apis/mail/v1/mailgroups/{mailgroup_id}/permission_members/batch_delete");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(body)?
        .send_empty()
        .await
    }
}

// ── PublicMailboxAlias resource ──

pub struct PublicMailboxAliasResource<'a> {
    config: &'a Config,
}

impl PublicMailboxAliasResource<'_> {
    /// POST /open-apis/mail/v1/public_mailboxes/:public_mailbox_id/aliases
    pub async fn create(
        &self,
        public_mailbox_id: &str,
        body: &CreatePublicMailboxAliasReqBody,
        option: &RequestOption,
    ) -> Result<CreatePublicMailboxAliasResp, LarkError> {
        let path = format!("/open-apis/mail/v1/public_mailboxes/{public_mailbox_id}/aliases");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(body)?
        .send_v2_response::<CreatePublicMailboxAliasRespData, CreatePublicMailboxAliasResp>()
        .await
    }

    /// DELETE /open-apis/mail/v1/public_mailboxes/:public_mailbox_id/aliases/:alias_id
    pub async fn delete(
        &self,
        public_mailbox_id: &str,
        alias_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path =
            format!("/open-apis/mail/v1/public_mailboxes/{public_mailbox_id}/aliases/{alias_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    /// GET /open-apis/mail/v1/public_mailboxes/:public_mailbox_id/aliases
    pub async fn list(
        &self,
        public_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<ListPublicMailboxAliasResp, LarkError> {
        let path = format!("/open-apis/mail/v1/public_mailboxes/{public_mailbox_id}/aliases");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_v2_response::<ListPublicMailboxAliasRespData, ListPublicMailboxAliasResp>()
        .await
    }
}

// ── User resource ──

pub struct UserResource<'a> {
    config: &'a Config,
}

impl UserResource<'_> {
    /// POST /open-apis/mail/v1/users/query
    pub async fn query(
        &self,
        body: &QueryUserReqBody,
        option: &RequestOption,
    ) -> Result<QueryUserResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/users/query",
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(body)?
        .send_v2_response::<QueryUserRespData, QueryUserResp>()
        .await
    }
}

// ── UserMailbox resource ──

pub struct UserMailboxResource<'a> {
    config: &'a Config,
}

impl UserMailboxResource<'_> {
    /// DELETE /open-apis/mail/v1/user_mailboxes/:user_mailbox_id
    pub async fn delete(
        &self,
        user_mailbox_id: &str,
        transfer_mailbox: Option<&str>,
        option: &RequestOption,
    ) -> Result<DeleteUserMailboxResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("transfer_mailbox", transfer_mailbox)
        .send_v2_response::<(), DeleteUserMailboxResp>()
        .await
    }
}

// ── UserMailboxAlias resource ──

pub struct UserMailboxAliasResource<'a> {
    config: &'a Config,
}

impl UserMailboxAliasResource<'_> {
    /// POST /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/aliases
    pub async fn create(
        &self,
        user_mailbox_id: &str,
        body: &CreateUserMailboxAliasReqBody,
        option: &RequestOption,
    ) -> Result<CreateUserMailboxAliasResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/aliases");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .json_body(body)?
        .send_v2_response::<CreateUserMailboxAliasRespData, CreateUserMailboxAliasResp>()
        .await
    }

    /// DELETE /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/aliases/:alias_id
    pub async fn delete(
        &self,
        user_mailbox_id: &str,
        alias_id: &str,
        option: &RequestOption,
    ) -> Result<DeleteUserMailboxAliasResp, LarkError> {
        let path =
            format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/aliases/{alias_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_v2_response::<(), DeleteUserMailboxAliasResp>()
        .await
    }

    /// GET /open-apis/mail/v1/user_mailboxes/:user_mailbox_id/aliases
    pub async fn list(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<ListUserMailboxAliasResp, LarkError> {
        let path = format!("/open-apis/mail/v1/user_mailboxes/{user_mailbox_id}/aliases");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_v2_response::<ListUserMailboxAliasRespData, ListUserMailboxAliasResp>()
        .await
    }
}

// ── UserMailboxEvent resource ──

pub struct UserMailboxEventResource<'a> {
    config: &'a Config,
}

impl UserMailboxEventResource<'_> {
    async fn change_subscription<R>(
        &self,
        path: &'static str,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<R, LarkError>
    where
        R: FromV2Response<()>,
    {
        validate_user_json(self.config, option)?;
        validate_path_id("user_mailbox_id", user_mailbox_id)?;
        // Both writes have no response fields. Accept an omitted data field or an empty object.
        let (api_resp, code_error, data) = RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .json_body(&serde_json::json!({"event_type": 1}))?
        .without_replay()
        .send_v2::<serde::de::IgnoredAny>()
        .await?;
        Ok(R::from_v2_response(api_resp, code_error, data.map(|_| ())))
    }

    /// Subscribe to incoming mail for a mailbox address or `me`.
    ///
    /// Requires a user token with `mail:event`. Sends once without retries or redirects.
    pub async fn subscribe(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<SubscribeUserMailboxEventResp, LarkError> {
        self.change_subscription(
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/event/subscribe",
            user_mailbox_id,
            option,
        )
        .await
    }

    /// List the subscribed event types for a mailbox address or `me`.
    ///
    /// Requires a user token with `mail:event`. Type 1 represents mail messages.
    pub async fn subscription(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<SubscriptionUserMailboxEventResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("user_mailbox_id", user_mailbox_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/event/subscription",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .send_v2_response::<SubscriptionUserMailboxEventRespData, SubscriptionUserMailboxEventResp>(
        )
        .await
    }

    /// Unsubscribe from incoming mail for a mailbox address or `me`.
    ///
    /// Requires a user token with `mail:event`. Sends once without retries or redirects.
    pub async fn unsubscribe(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<UnsubscribeUserMailboxEventResp, LarkError> {
        self.change_subscription(
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/event/unsubscribe",
            user_mailbox_id,
            option,
        )
        .await
    }
}

// ── Version struct ──

pub struct V1<'a> {
    pub mailgroup: MailgroupResource<'a>,
    pub mailgroup_alias: MailgroupAliasResource<'a>,
    pub mailgroup_manager: MailgroupManagerResource<'a>,
    pub mailgroup_member: MailgroupMemberResource<'a>,
    pub mailgroup_permission_member: MailgroupPermissionMemberResource<'a>,
    pub public_mailbox: PublicMailboxResource<'a>,
    pub public_mailbox_alias: PublicMailboxAliasResource<'a>,
    pub public_mailbox_member: PublicMailboxMemberResource<'a>,
    pub user: UserResource<'a>,
    pub user_mailbox: UserMailboxResource<'a>,
    pub user_mailbox_alias: UserMailboxAliasResource<'a>,
    /// Manage the signed-in user's allowed senders.
    pub user_mailbox_allow_sender: UserMailboxSenderResource<'a>,
    /// Manage the signed-in user's blocked senders.
    pub user_mailbox_blocked_sender: UserMailboxSenderResource<'a>,
    /// Manage and submit personal drafts with a user token.
    pub user_mailbox_draft: UserMailboxDraftResource<'a>,
    pub user_mailbox_event: UserMailboxEventResource<'a>,
    pub user_mailbox_message: UserMailboxMessageResource<'a>,
    /// Request a recall and check per-recipient progress for sent mail.
    pub user_mailbox_sent_message: UserMailboxSentMessageResource<'a>,
    pub user_mailbox_thread: UserMailboxThreadResource<'a>,
    pub user_mailbox_message_attachment: UserMailboxMessageAttachmentResource<'a>,
    /// Retrieve attachment links for a personal mail template.
    pub user_mailbox_template_attachment: UserMailboxTemplateAttachmentResource<'a>,
    pub user_mailbox_folder: UserMailboxFolderResource<'a>,
    /// List labels and inspect individual unread counts.
    pub user_mailbox_label: UserMailboxLabelResource<'a>,
    /// Inspect and update personal automatic replies.
    pub user_mailbox_setting: UserMailboxSettingResource<'a>,
    pub user_mailbox_mail_contact: UserMailboxMailContactResource<'a>,
    pub user_mailbox_rule: UserMailboxRuleResource<'a>,
}

impl<'a> V1<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self {
            mailgroup: MailgroupResource { config },
            mailgroup_alias: MailgroupAliasResource { config },
            mailgroup_manager: MailgroupManagerResource { config },
            mailgroup_member: MailgroupMemberResource { config },
            mailgroup_permission_member: MailgroupPermissionMemberResource { config },
            public_mailbox: PublicMailboxResource { config },
            public_mailbox_alias: PublicMailboxAliasResource { config },
            public_mailbox_member: PublicMailboxMemberResource { config },
            user: UserResource { config },
            user_mailbox: UserMailboxResource { config },
            user_mailbox_alias: UserMailboxAliasResource { config },
            user_mailbox_allow_sender: UserMailboxSenderResource::allowed(config),
            user_mailbox_blocked_sender: UserMailboxSenderResource::blocked(config),
            user_mailbox_draft: UserMailboxDraftResource { config },
            user_mailbox_event: UserMailboxEventResource { config },
            user_mailbox_message: UserMailboxMessageResource { config },
            user_mailbox_sent_message: UserMailboxSentMessageResource { config },
            user_mailbox_thread: UserMailboxThreadResource { config },
            user_mailbox_message_attachment: UserMailboxMessageAttachmentResource { config },
            user_mailbox_template_attachment: UserMailboxTemplateAttachmentResource { config },
            user_mailbox_folder: UserMailboxFolderResource { config },
            user_mailbox_label: UserMailboxLabelResource { config },
            user_mailbox_setting: UserMailboxSettingResource { config },
            user_mailbox_mail_contact: UserMailboxMailContactResource { config },
            user_mailbox_rule: UserMailboxRuleResource { config },
        }
    }
}
