//! Message reads and opt-in decoding of Mail body fields.

use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::{DecodeError, Engine};
use serde::{Deserialize, Serialize};

use super::{
    GetUserMailboxMessageResp, GetUserMailboxMessageRespData, ListUserMailboxMessageResp,
    ListUserMailboxMessageRespData, MailAddress, Message, UserMailboxMessageResource,
};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    PageQuery, RestRequest, validate_path_id, validate_user_json, validate_user_or_tenant_json,
};

/// Amount of content requested for each message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MailMessageFormat {
    /// Headers, labels and preview without the full body.
    Metadata,
    /// Include plain text and omit HTML.
    PlainTextFull,
    /// Include both body formats when available.
    Full,
}

impl MailMessageFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Metadata => "metadata",
            Self::PlainTextFull => "plain_text_full",
            Self::Full => "full",
        }
    }
}

/// List message IDs for one mailbox.
#[derive(Clone, Copy)]
#[must_use]
pub struct ListUserMailboxMessageQuery<'a> {
    mailbox: &'a str,
    page: PageQuery<'a>,
    folder_id: Option<&'a str>,
    label_id: Option<&'a str>,
    only_unread: Option<bool>,
}

impl<'a> ListUserMailboxMessageQuery<'a> {
    /// Use a mailbox address or, with a user token, `me`.
    pub fn new(mailbox: &'a str) -> Self {
        Self {
            mailbox,
            page: PageQuery::new(),
            folder_id: None,
            label_id: None,
            only_unread: None,
        }
    }

    /// Set the list page size (1–20) and optional opaque continuation.
    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    /// Select a folder by ID, such as `INBOX`.
    pub fn folder_id(mut self, id: impl Into<Option<&'a str>>) -> Self {
        self.folder_id = id.into();
        self
    }

    /// Select a label by ID, such as `FLAGGED`.
    pub fn label_id(mut self, id: &'a str) -> Self {
        self.label_id = Some(id);
        self
    }

    /// Send the unread filter, including an explicit false.
    pub fn only_unread(mut self, value: impl Into<Option<bool>>) -> Self {
        self.only_unread = value.into();
        self
    }
}

/// Read one message by its Open Platform message ID.
#[derive(Clone, Copy)]
#[must_use]
pub struct GetUserMailboxMessageQuery<'a> {
    mailbox: &'a str,
    message_id: &'a str,
    format: Option<MailMessageFormat>,
}

impl<'a> GetUserMailboxMessageQuery<'a> {
    /// Use a mailbox address or, with a user token, `me`.
    pub fn new(mailbox: &'a str, message_id: &'a str) -> Self {
        Self {
            mailbox,
            message_id,
            format: None,
        }
    }

    /// Request a specific content format. Omit to use the service default.
    pub fn format(mut self, format: MailMessageFormat) -> Self {
        self.format = Some(format);
        self
    }
}

/// One batch of message IDs and an optional content format.
#[derive(Clone, Copy, Serialize)]
#[must_use]
pub struct BatchGetUserMailboxMessageReqBody<'a> {
    message_ids: &'a [&'a str],
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    include_applink: Option<bool>,
}

impl<'a> BatchGetUserMailboxMessageReqBody<'a> {
    /// Supply a nonempty batch of message IDs from a list, event or search.
    pub fn new(message_ids: &'a [&'a str]) -> Self {
        Self {
            message_ids,
            format: None,
            include_applink: None,
        }
    }

    /// Select the content format for every message in this batch.
    pub fn format(mut self, format: MailMessageFormat) -> Self {
        self.format = Some(format.as_str());
        self
    }

    /// Request a link to each message in the Lark app.
    pub fn include_applink(mut self, include: bool) -> Self {
        self.include_applink = Some(include);
        self
    }
}

/// Messages returned by the service for a single batch.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BatchGetUserMailboxMessageRespData {
    /// Server order. Match by message ID to detect omitted results.
    #[serde(default)]
    pub messages: Vec<Message>,
}

impl_resp_v2!(
    BatchGetUserMailboxMessageResp,
    BatchGetUserMailboxMessageRespData,
    redacted
);

/// A single recipient's delivery state, as reported by Mail.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SendStatusDetail {
    /// Recipient address and display name, when available.
    pub recipient: Option<MailAddress>,
    /// 0 unknown, 1 delivering, 2 retrying, 3 bounced, 4 delivered,
    /// 5 awaiting approval, 6 rejected by approver. Other codes are preserved.
    pub status: Option<i32>,
    /// Last state change in Unix seconds.
    pub last_updated_time: Option<i64>,
}

redacted_debug!(SendStatusDetail);

/// A snapshot of delivery progress for one sent message.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SendStatusUserMailboxMessageRespData {
    /// Business message ID returned by the service.
    pub message_id: Option<String>,
    /// Recipient results in server order. An omitted list does not imply delivery.
    pub details: Option<Vec<SendStatusDetail>>,
}

redacted_debug!(SendStatusUserMailboxMessageRespData);
impl_resp_v2!(
    SendStatusUserMailboxMessageResp,
    SendStatusUserMailboxMessageRespData,
    redacted
);

pub(super) fn validate_mailbox(
    config: &Config,
    mailbox: &str,
    option: &RequestOption,
) -> Result<(), LarkError> {
    validate_path_id("user_mailbox_id", mailbox)?;
    if mailbox == "me" {
        validate_user_json(config, option)
    } else {
        validate_user_or_tenant_json(config, option)
    }
}

pub(super) fn validate_message_ids(ids: &[&str]) -> Result<(), LarkError> {
    if ids.is_empty() || ids.iter().any(|id| id.trim().is_empty()) {
        return Err(LarkError::missing(
            "message_ids",
            "expected nonblank message IDs",
        ));
    }
    Ok(())
}

impl UserMailboxMessageResource<'_> {
    /// Read delivery status for a business message ID with a user token and
    /// `mail:user_mailbox.message:readonly`. Normal GET retries apply.
    /// This takes one snapshot without polling or sending another message.
    pub async fn send_status(
        &self,
        user_mailbox_id: &str,
        message_id: &str,
        option: &RequestOption,
    ) -> Result<SendStatusUserMailboxMessageResp, LarkError> {
        validate_path_id("user_mailbox_id", user_mailbox_id)?;
        validate_path_id("message_id", message_id)?;
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/send_status",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("message_id", message_id)
        .send_v2_response::<SendStatusUserMailboxMessageRespData, SendStatusUserMailboxMessageResp>(
        )
        .await
    }

    /// List one page of IDs with a user or tenant token and
    /// `mail:user_mailbox.message:readonly`. Normal GET retries apply.
    pub async fn list_by_query(
        &self,
        query: &ListUserMailboxMessageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListUserMailboxMessageResp, LarkError> {
        validate_mailbox(self.config, query.mailbox, option)?;
        if query.page.page_size.is_some_and(|n| !(1..=20).contains(&n))
            || query.page.page_token.is_some_and(str::is_empty)
        {
            return Err(LarkError::invalid(
                "pagination",
                "invalid message list pagination",
            ));
        }
        if query.folder_id.is_some_and(|s| s.trim().is_empty())
            || query.label_id.is_some_and(|s| s.trim().is_empty())
            || (query.folder_id.is_some() && query.label_id.is_some())
        {
            return Err(LarkError::conflict(
                "folder_id",
                "choose a nonblank folder_id or label_id",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", query.mailbox)
        .page_query(query.page)
        .query("folder_id", query.folder_id)
        .query("only_unread", query.only_unread)
        .query("label_id", query.label_id)
        .send_v2_response::<ListUserMailboxMessageRespData, ListUserMailboxMessageResp>()
        .await
    }

    /// Read a message with a user or tenant token and `mail:user_mailbox.message:readonly`.
    /// Subject, address and body fields require their respective scopes. Normal GET retries apply.
    pub async fn get_by_query(
        &self,
        query: &GetUserMailboxMessageQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetUserMailboxMessageResp, LarkError> {
        validate_mailbox(self.config, query.mailbox, option)?;
        validate_path_id("message_id", query.message_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", query.mailbox)
        .path_param("message_id", query.message_id)
        .query("format", query.format.map(MailMessageFormat::as_str))
        .send_v2_response::<GetUserMailboxMessageRespData, GetUserMailboxMessageResp>()
        .await
    }

    /// Read one batch using the same scopes and user or tenant identity as
    /// [`Self::get_by_query`]. Normal retries apply. No chunking or follow-up reads.
    pub async fn batch_get(
        &self,
        mailbox: &str,
        body: &BatchGetUserMailboxMessageReqBody<'_>,
        option: &RequestOption,
    ) -> Result<BatchGetUserMailboxMessageResp, LarkError> {
        validate_mailbox(self.config, mailbox, option)?;
        validate_message_ids(body.message_ids)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/batch_get",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .json_body(body)?
        .send_v2_response::<BatchGetUserMailboxMessageRespData, BatchGetUserMailboxMessageResp>()
        .await
    }
}

/// Reason a Mail body field could not be decoded, without message contents.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MailBodyDecodeFailure {
    /// Invalid Base64URL byte offset.
    #[error("invalid Base64URL byte at offset {0}")]
    InvalidByte(usize),
    /// Number of encoded symbols cannot represent whole bytes.
    #[error("invalid Base64URL length {0}")]
    InvalidLength(usize),
    /// Nonzero unused bits in the last symbol.
    #[error("invalid final Base64URL symbol at offset {0}")]
    InvalidLastSymbol(usize),
    /// Incorrect number or placement of padding characters.
    #[error("invalid Base64URL padding")]
    InvalidPadding,
    /// Offset of the first invalid UTF-8 sequence in the decoded bytes.
    #[error("invalid UTF-8 at offset {0}")]
    InvalidUtf8(usize),
}

fn decode_text(field: &'static str, encoded: Option<&str>) -> Result<Option<String>, LarkError> {
    let Some(value) = encoded else {
        return Ok(None);
    };
    let failure = |reason| LarkError::MailBodyDecode { field, reason };
    let engine = if value.ends_with('=') {
        &URL_SAFE
    } else {
        &URL_SAFE_NO_PAD
    };
    let bytes = engine.decode(value).map_err(|err| {
        failure(match err {
            DecodeError::InvalidByte(i, _) => MailBodyDecodeFailure::InvalidByte(i),
            DecodeError::InvalidLength(n) => MailBodyDecodeFailure::InvalidLength(n),
            DecodeError::InvalidLastSymbol(i, _) => MailBodyDecodeFailure::InvalidLastSymbol(i),
            DecodeError::InvalidPadding => MailBodyDecodeFailure::InvalidPadding,
        })
    })?;
    String::from_utf8(bytes).map(Some).map_err(|err| {
        failure(MailBodyDecodeFailure::InvalidUtf8(
            err.utf8_error().valid_up_to(),
        ))
    })
}

impl Message {
    /// Decode the Base64URL preview as UTF-8, preserving absent and empty values.
    pub fn decode_body_preview(&self) -> Result<Option<String>, LarkError> {
        decode_text("body_preview", self.body_preview.as_deref())
    }

    /// Decode the Base64URL plain text as UTF-8. An absent body returns `None`.
    pub fn decode_body_plain_text(&self) -> Result<Option<String>, LarkError> {
        decode_text("body_plain_text", self.body_plain_text.as_deref())
    }

    /// Decode the Base64URL HTML as UTF-8. Treat the result as untrusted HTML.
    pub fn decode_body_html(&self) -> Result<Option<String>, LarkError> {
        decode_text("body_html", self.body_html.as_deref())
    }
}
