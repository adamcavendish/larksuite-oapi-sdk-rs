use super::messages::validate_mailbox;
use super::{
    Label, MailAddress, Message, UserMailboxLabelResource, UserMailboxMessageResource,
    UserMailboxResource, UserMailboxSettingResource, V1,
};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_json};

/// Response data for accessible mailboxes user mailbox.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct AccessibleMailboxesUserMailboxRespData {
    /// Accessible mailboxes.
    #[serde(default)]
    pub accessible_mailboxes: Option<Vec<EmailInfo>>,
}
redacted_debug!(AccessibleMailboxesUserMailboxRespData);

/// Request body for create user mailbox label.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CreateUserMailboxLabelReqBody {
    /// Label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<LabelInput>,
}
redacted_debug!(CreateUserMailboxLabelReqBody);

/// Response data for create user mailbox label.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateUserMailboxLabelRespData {
    /// Label.
    #[serde(default)]
    pub label: Option<Label>,
}
redacted_debug!(CreateUserMailboxLabelRespData);

/// Request body for create user mailbox template.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct CreateUserMailboxTemplateReqBody {
    /// Template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<Template>,
}
redacted_debug!(CreateUserMailboxTemplateReqBody);

/// Response data for create user mailbox template.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct CreateUserMailboxTemplateRespData {
    /// Template.
    #[serde(default)]
    pub template: Option<Template>,
}
redacted_debug!(CreateUserMailboxTemplateRespData);

/// Email info.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct EmailInfo {
    /// Email address.
    #[serde(default)]
    pub email_address: Option<String>,
    /// Email type.
    #[serde(default)]
    pub email_type: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Is selectable in lark mail client.
    #[serde(default)]
    pub is_selectable_in_lark_mail_client: Option<bool>,
}
redacted_debug!(EmailInfo);

/// Response data for get signatures user mailbox setting.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetSignaturesUserMailboxSettingRespData {
    /// Signatures.
    #[serde(default)]
    pub signatures: Option<Vec<UserMailboxSignature>>,
    /// Usages.
    #[serde(default)]
    pub usages: Option<Vec<UserMailboxSignatureUsage>>,
}
redacted_debug!(GetSignaturesUserMailboxSettingRespData);

/// Response data for get user mailbox template.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetUserMailboxTemplateRespData {
    /// Template.
    #[serde(default)]
    pub template: Option<Template>,
}
redacted_debug!(GetUserMailboxTemplateRespData);

/// Label input.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct LabelInput {
    /// Name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Background color.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
}
redacted_debug!(LabelInput);

/// Response data for list thread message user mailbox message.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ListThreadMessageUserMailboxMessageRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<MessageMeta>>,
}
redacted_debug!(ListThreadMessageUserMailboxMessageRespData);

/// Response data for list user mailbox template.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ListUserMailboxTemplateRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<Template>>,
}
redacted_debug!(ListUserMailboxTemplateRespData);

/// Mail header.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct MailHeader {
    /// Message ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
}
redacted_debug!(MailHeader);

/// Message meta.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct MessageMeta {
    /// Message ID.
    #[serde(default)]
    pub message_id: Option<String>,
    /// Thread ID.
    #[serde(default)]
    pub thread_id: Option<String>,
    /// Folder ID.
    #[serde(default)]
    pub folder_id: Option<String>,
    /// Smtp message ID.
    #[serde(default)]
    pub smtp_message_id: Option<String>,
    /// Internal date.
    #[serde(default)]
    pub internal_date: Option<String>,
    /// Message state.
    #[serde(default)]
    pub message_state: Option<i64>,
    /// Message.
    #[serde(default)]
    pub message: Option<Message>,
}
redacted_debug!(MessageMeta);

/// Multi entity search item.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct MultiEntitySearchItem {
    /// Type.
    #[serde(default, rename = "type")]
    pub type_: Option<String>,
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Email.
    #[serde(default)]
    pub email: Option<String>,
    /// Display name.
    #[serde(default)]
    pub display_name: Option<String>,
    /// Member count.
    #[serde(default)]
    pub member_count: Option<i64>,
    /// User ID.
    #[serde(default)]
    pub user_id: Option<String>,
    /// Department.
    #[serde(default)]
    pub department: Option<String>,
    /// Chat ID.
    #[serde(default)]
    pub chat_id: Option<String>,
    /// Tag.
    #[serde(default)]
    pub tag: Option<String>,
}
redacted_debug!(MultiEntitySearchItem);

/// Request body for patch user mailbox label.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct PatchUserMailboxLabelReqBody {
    /// Label.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<LabelInput>,
}
redacted_debug!(PatchUserMailboxLabelReqBody);

/// Response data for patch user mailbox label.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct PatchUserMailboxLabelRespData {
    /// Label.
    #[serde(default)]
    pub label: Option<Label>,
}
redacted_debug!(PatchUserMailboxLabelRespData);

/// Response data for profile user mailbox.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct ProfileUserMailboxRespData {
    /// Primary email address.
    #[serde(default)]
    pub primary_email_address: Option<String>,
    /// Not found reason.
    #[serde(default)]
    pub not_found_reason: Option<String>,
}
redacted_debug!(ProfileUserMailboxRespData);

/// Request body for search multi entity.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct SearchMultiEntityReqBody {
    /// Query.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// Size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<i64>,
}
redacted_debug!(SearchMultiEntityReqBody);

/// Response data for search multi entity.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct SearchMultiEntityRespData {
    /// Items.
    #[serde(default)]
    pub items: Option<Vec<MultiEntitySearchItem>>,
    /// Notice.
    #[serde(default)]
    pub notice: Option<String>,
}
redacted_debug!(SearchMultiEntityRespData);

/// Response data for send as user mailbox setting.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct SendAsUserMailboxSettingRespData {
    /// Sendable addresses.
    #[serde(default)]
    pub sendable_addresses: Option<Vec<EmailInfo>>,
}
redacted_debug!(SendAsUserMailboxSettingRespData);

/// Template.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct Template {
    /// Template ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_id: Option<String>,
    /// Name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    /// HTML or plain text up to 3 MiB in UTF-8.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_content: Option<String>,
    /// Is plain text mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_plain_text_mode: Option<bool>,
    /// Tos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tos: Option<Vec<MailAddress>>,
    /// Ccs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ccs: Option<Vec<MailAddress>>,
    /// Bccs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bccs: Option<Vec<MailAddress>>,
    /// Attachments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<TemplateAttachment>>,
    /// Create time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time: Option<String>,
}
redacted_debug!(Template);

fn validate_template(template: Option<&Template>) -> Result<(), LarkError> {
    let template = template.ok_or_else(|| LarkError::missing_parameter("template"))?;
    if template
        .name
        .as_deref()
        .is_some_and(|name| name.chars().count() > 100)
    {
        return Err(LarkError::out_of_range(
            "name",
            "template name exceeds 100 characters",
        ));
    }
    if template
        .subject
        .as_deref()
        .is_some_and(|subject| subject.chars().count() > 1000)
    {
        return Err(LarkError::out_of_range(
            "subject",
            "template subject exceeds 1000 characters",
        ));
    }
    if template
        .template_content
        .as_deref()
        .is_some_and(|body| body.len() > 3 * 1024 * 1024)
    {
        return Err(LarkError::out_of_range(
            "content",
            "template content exceeds 3 MiB",
        ));
    }
    Ok(())
}

/// Template attachment.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub struct TemplateAttachment {
    /// Filename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    /// ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Attachment type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment_type: Option<i64>,
    /// Is inline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_inline: Option<bool>,
    /// Cid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cid: Option<String>,
}
redacted_debug!(TemplateAttachment);

/// Request body for update user mailbox template.
#[derive(Clone, Default, serde::Serialize)]
#[non_exhaustive]
pub struct UpdateUserMailboxTemplateReqBody {
    /// Template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<Template>,
}
redacted_debug!(UpdateUserMailboxTemplateReqBody);

/// Response data for update user mailbox template.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UpdateUserMailboxTemplateRespData {
    /// Template.
    #[serde(default)]
    pub template: Option<Template>,
}
redacted_debug!(UpdateUserMailboxTemplateRespData);

/// User mailbox signature image.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UserMailboxSignatureImage {
    /// Image name.
    #[serde(default)]
    pub image_name: Option<String>,
    /// File key.
    #[serde(default)]
    pub file_key: Option<String>,
    /// Cid.
    #[serde(default)]
    pub cid: Option<String>,
    /// File size.
    #[serde(default)]
    pub file_size: Option<String>,
    /// Image width.
    #[serde(default)]
    pub image_width: Option<i64>,
    /// Image height.
    #[serde(default)]
    pub image_height: Option<i64>,
    /// Download URL.
    #[serde(default)]
    pub download_url: Option<String>,
}
redacted_debug!(UserMailboxSignatureImage);

/// User mailbox signature.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UserMailboxSignature {
    /// ID.
    #[serde(default)]
    pub id: Option<String>,
    /// Name.
    #[serde(default)]
    pub name: Option<String>,
    /// Content.
    #[serde(default)]
    pub content: Option<String>,
    /// Signature type.
    #[serde(default)]
    pub signature_type: Option<String>,
    /// Signature device.
    #[serde(default)]
    pub signature_device: Option<String>,
    /// Template JSON keys.
    #[serde(default)]
    pub template_json_keys: Option<Vec<String>>,
    /// Images.
    #[serde(default)]
    pub images: Option<Vec<UserMailboxSignatureImage>>,
    /// User fields.
    #[serde(default)]
    pub user_fields: Option<std::collections::BTreeMap<String, UserMailboxSignatureI18nVal>>,
}
redacted_debug!(UserMailboxSignature);

/// User mailbox signature localized val.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UserMailboxSignatureI18nVal {
    /// Default val.
    #[serde(default)]
    pub default_val: Option<String>,
    /// Localized vals.
    #[serde(default)]
    pub i18n_vals: Option<std::collections::BTreeMap<String, String>>,
}
redacted_debug!(UserMailboxSignatureI18nVal);

/// User mailbox signature usage.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct UserMailboxSignatureUsage {
    /// Email address.
    #[serde(default)]
    pub email_address: Option<String>,
    /// Send mail signature ID.
    #[serde(default)]
    pub send_mail_signature_id: Option<String>,
    /// Reply signature ID.
    #[serde(default)]
    pub reply_signature_id: Option<String>,
}
redacted_debug!(UserMailboxSignatureUsage);
impl_resp_v2!(SearchMultiEntityResp, SearchMultiEntityRespData, redacted);
impl_resp_v2!(
    AccessibleMailboxesUserMailboxResp,
    AccessibleMailboxesUserMailboxRespData,
    redacted
);
impl_resp_v2!(ProfileUserMailboxResp, ProfileUserMailboxRespData, redacted);
impl_resp_v2!(
    CreateUserMailboxLabelResp,
    CreateUserMailboxLabelRespData,
    redacted
);
impl_resp_v2!(
    PatchUserMailboxLabelResp,
    PatchUserMailboxLabelRespData,
    redacted
);

/// Query parameters for `user_mailbox_message.list_thread_message`. Omitted values use platform defaults.
#[derive(Clone, Default)]
#[non_exhaustive]
pub struct ListThreadMessageUserMailboxMessageQuery {
    /// Format.
    pub format: Option<String>,
    /// Include spam trash.
    pub include_spam_trash: Option<bool>,
}
redacted_debug!(ListThreadMessageUserMailboxMessageQuery);
impl_resp_v2!(
    ListThreadMessageUserMailboxMessageResp,
    ListThreadMessageUserMailboxMessageRespData,
    redacted
);
impl_resp_v2!(
    GetSignaturesUserMailboxSettingResp,
    GetSignaturesUserMailboxSettingRespData,
    redacted
);
impl_resp_v2!(
    SendAsUserMailboxSettingResp,
    SendAsUserMailboxSettingRespData,
    redacted
);
impl_resp_v2!(
    CreateUserMailboxTemplateResp,
    CreateUserMailboxTemplateRespData,
    redacted
);
impl_resp_v2!(
    GetUserMailboxTemplateResp,
    GetUserMailboxTemplateRespData,
    redacted
);
impl_resp_v2!(
    ListUserMailboxTemplateResp,
    ListUserMailboxTemplateRespData,
    redacted
);
impl_resp_v2!(
    UpdateUserMailboxTemplateResp,
    UpdateUserMailboxTemplateRespData,
    redacted
);

/// Operations for multi entity.
pub struct MultiEntityResource<'a> {
    config: &'a crate::config::Config,
}

/// Operations for user mailbox template.
pub struct UserMailboxTemplateResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V1<'a> {
    /// Access multi entity operations.
    pub fn multi_entity(&self) -> MultiEntityResource<'a> {
        MultiEntityResource {
            config: self.mailgroup.config,
        }
    }

    /// Access user mailbox template operations.
    pub fn user_mailbox_template(&self) -> UserMailboxTemplateResource<'a> {
        UserMailboxTemplateResource {
            config: self.mailgroup.config,
        }
    }
}

impl MultiEntityResource<'_> {
    /// POST `/open-apis/mail/v1/multi_entity/search`. Requires a user token.
    /// Sends once without retries or redirects.
    pub async fn search(
        &self,
        user_id_type: Option<&str>,
        body: &SearchMultiEntityReqBody,
        option: &RequestOption,
    ) -> Result<SearchMultiEntityResp, LarkError> {
        validate_user_json(self.config, option)?;
        if body
            .query
            .as_deref()
            .is_none_or(|q| !(1..=50).contains(&q.chars().count()))
            || body.size.is_some_and(|size| !(1..=20).contains(&size))
        {
            return Err(LarkError::out_of_range(
                "query",
                "query requires 1 to 50 characters and size must be between 1 and 20",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/multi_entity/search",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<SearchMultiEntityRespData, SearchMultiEntityResp>()
        .await
    }
}

impl UserMailboxResource<'_> {
    /// GET `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/accessible_mailboxes`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn accessible_mailboxes(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<AccessibleMailboxesUserMailboxResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;

        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/accessible_mailboxes",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .retry_same_request()
        .send_v2_response::<AccessibleMailboxesUserMailboxRespData, _>()
        .await
    }

    /// GET `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/profile`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn profile(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<ProfileUserMailboxResp, LarkError> {
        validate_path_id("user_mailbox_id", user_mailbox_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/profile",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .retry_same_request()
        .send_v2_response::<ProfileUserMailboxRespData, ProfileUserMailboxResp>()
        .await
    }
}

impl UserMailboxLabelResource<'_> {
    /// POST `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        user_mailbox_id: &str,
        body: &CreateUserMailboxLabelReqBody,
        option: &RequestOption,
    ) -> Result<CreateUserMailboxLabelResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;

        if body
            .label
            .as_ref()
            .and_then(|label| label.name.as_deref())
            .is_none_or(|name| name.trim().is_empty())
        {
            return Err(LarkError::missing("name", "a label name is required"));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<CreateUserMailboxLabelRespData, CreateUserMailboxLabelResp>()
        .await
    }

    /// DELETE `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels/:label_id`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn delete(
        &self,
        user_mailbox_id: &str,
        label_id: &str,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("label_id", label_id)?;

        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels/:label_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("label_id", label_id)
        .without_replay()
        .send_empty()
        .await
    }

    /// PATCH `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels/:label_id`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn patch(
        &self,
        user_mailbox_id: &str,
        label_id: &str,
        body: &PatchUserMailboxLabelReqBody,
        option: &RequestOption,
    ) -> Result<PatchUserMailboxLabelResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("label_id", label_id)?;

        if body
            .label
            .as_ref()
            .is_none_or(|label| label.name.is_none() && label.background_color.is_none())
        {
            return Err(LarkError::missing(
                "label",
                "a label name or background color is required",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/labels/:label_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("label_id", label_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<PatchUserMailboxLabelRespData, PatchUserMailboxLabelResp>()
        .await
    }
}

impl UserMailboxMessageResource<'_> {
    /// GET `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/:thread_id/messages`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn list_thread_message(
        &self,
        user_mailbox_id: &str,
        thread_id: &str,
        query: &ListThreadMessageUserMailboxMessageQuery,
        option: &RequestOption,
    ) -> Result<ListThreadMessageUserMailboxMessageResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("thread_id", thread_id)?;

        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/threads/:thread_id/messages",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("thread_id", thread_id)
        .query("format", query.format.as_deref())
        .query("include_spam_trash", query.include_spam_trash)
        .retry_same_request()
        .send_v2_response::<ListThreadMessageUserMailboxMessageRespData, _>()
        .await
    }
}

impl UserMailboxSettingResource<'_> {
    /// GET `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/settings/signatures`. Requires a user token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get_signatures(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<GetSignaturesUserMailboxSettingResp, LarkError> {
        validate_path_id("user_mailbox_id", user_mailbox_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/settings/signatures",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .retry_same_request()
        .send_v2_response::<GetSignaturesUserMailboxSettingRespData, _>()
        .await
    }

    /// GET `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/settings/send_as`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn send_as(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<SendAsUserMailboxSettingResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;

        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/settings/send_as",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .retry_same_request()
        .send_v2_response::<SendAsUserMailboxSettingRespData, SendAsUserMailboxSettingResp>()
        .await
    }
}

impl UserMailboxTemplateResource<'_> {
    /// POST `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn create(
        &self,
        user_mailbox_id: &str,
        body: &CreateUserMailboxTemplateReqBody,
        option: &RequestOption,
    ) -> Result<CreateUserMailboxTemplateResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;

        validate_template(body.template.as_ref())?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<CreateUserMailboxTemplateRespData, CreateUserMailboxTemplateResp>()
        .await
    }

    /// DELETE `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn delete(
        &self,
        user_mailbox_id: &str,
        template_id: &str,
        option: &RequestOption,
    ) -> Result<crate::service::common::EmptyResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("template_id", template_id)?;

        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("template_id", template_id)
        .without_replay()
        .send_empty()
        .await
    }

    /// GET `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get(
        &self,
        user_mailbox_id: &str,
        template_id: &str,
        option: &RequestOption,
    ) -> Result<GetUserMailboxTemplateResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("template_id", template_id)?;

        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("template_id", template_id)
        .retry_same_request()
        .send_v2_response::<GetUserMailboxTemplateRespData, GetUserMailboxTemplateResp>()
        .await
    }

    /// GET `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates`. Requires a user or tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn list(
        &self,
        user_mailbox_id: &str,
        option: &RequestOption,
    ) -> Result<ListUserMailboxTemplateResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;

        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .retry_same_request()
        .send_v2_response::<ListUserMailboxTemplateRespData, ListUserMailboxTemplateResp>()
        .await
    }

    /// PUT `/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id`. Requires a user or tenant token.
    /// Sends once without retries or redirects.
    pub async fn update(
        &self,
        user_mailbox_id: &str,
        template_id: &str,
        body: &UpdateUserMailboxTemplateReqBody,
        option: &RequestOption,
    ) -> Result<UpdateUserMailboxTemplateResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("template_id", template_id)?;

        validate_template(body.template.as_ref())?;
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("template_id", template_id)
        .without_replay()
        .json_body(body)?
        .send_v2_response::<UpdateUserMailboxTemplateRespData, UpdateUserMailboxTemplateResp>()
        .await
    }
}
