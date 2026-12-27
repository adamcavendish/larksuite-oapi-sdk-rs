//! Personal drafts and explicit submission of saved mail.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE;
use serde::{Deserialize, Serialize};

use super::Message;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{
    FromV2Response, PageQuery, RestRequest, validate_path_id, validate_user_json,
};
use crate::service::search_cursor::{SearchCursor, continuation};

/// Content to return for a saved draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MailDraftFormat {
    /// Message metadata only.
    Metadata,
    /// The parsed message (the service default).
    Full,
    /// Original Base64URL-encoded EML in [Message::raw].
    Raw,
}

/// A saved draft. List results generally contain only the ID.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MailDraft {
    /// Draft ID for reading, replacing, sending or deleting the draft.
    pub id: Option<String>,
    /// Content in the requested format, when available.
    pub message: Option<Message>,
}
redacted_debug!(MailDraft);

/// A read or save result. After a save use the latest returned ID.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MailDraftData {
    /// Draft returned by the service.
    pub draft: Option<MailDraft>,
    /// Private preview link returned by create or update.
    pub reference: Option<String>,
}
redacted_debug!(MailDraftData);
impl_resp_v2!(MailDraftResp, MailDraftData, redacted);

/// One page of draft identifiers in service order.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct ListUserMailboxDraftRespData {
    /// Drafts on this page.
    #[serde(default)]
    pub items: Vec<MailDraft>,
    /// Whether another page is available.
    pub has_more: Option<bool>,
    /// Opaque continuation for the next request.
    pub page_token: Option<String>,
}
redacted_debug!(ListUserMailboxDraftRespData);
impl_resp_v2!(
    ListUserMailboxDraftResp,
    ListUserMailboxDraftRespData,
    redacted
);
impl_resp_v2!(MailDraftActionResp, (), redacted);

// Both deletion and cancellation can return an empty object or omit data.
async fn send_action(request: RestRequest<'_>) -> Result<MailDraftActionResp, LarkError> {
    let (api_resp, code_error, data) = request.send_v2::<serde::de::IgnoredAny>().await?;
    Ok(MailDraftActionResp::from_v2_response(
        api_resp,
        code_error,
        data.map(|_| ()),
    ))
}

/// When Mail should submit the saved draft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MailDraftSendTime {
    /// Omit the request body.
    Now,
    /// Unix seconds, at least five minutes in the future.
    At(i64),
}

/// The mailbox prevented automation from sending this draft.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct AutomationSendDisable {
    /// Service explanation, if provided.
    pub reason: Option<String>,
    /// Service guidance or settings link, if provided.
    pub reference: Option<String>,
}
redacted_debug!(AutomationSendDisable);

/// Mail's response to a draft submission. Check [SendUserMailboxDraftResp::outcome]
/// before using the IDs.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct SendUserMailboxDraftRespData {
    /// Business message ID, distinct from the draft ID.
    pub message_id: Option<String>,
    /// Conversation ID.
    pub thread_id: Option<String>,
    /// Recall availability as reported by Mail, including unknown values.
    pub recall_status: Option<String>,
    /// A mailbox policy block takes precedence over any message ID.
    pub automation_send_disable: Option<AutomationSendDisable>,
}
redacted_debug!(SendUserMailboxDraftRespData);

/// Submission result, independent of eventual recipient delivery.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum MailDraftSendOutcome<'a> {
    /// The mailbox blocked automation, even if the response includes a message ID.
    Disabled(&'a AutomationSendDisable),
    /// Mail accepted the submission. The ID can be used for status or cancellation.
    Accepted(&'a str),
    /// The service returned no usable message ID or explicit block.
    Unknown,
}

/// Response to an immediate or scheduled draft submission.
#[derive(Clone)]
#[non_exhaustive]
pub struct SendUserMailboxDraftResp {
    /// Original HTTP response. Keep its contents private.
    pub api_resp: ApiResp,
    /// Original result fields, including any block explanation.
    pub data: Option<SendUserMailboxDraftRespData>,
}
redacted_debug!(SendUserMailboxDraftResp);

impl SendUserMailboxDraftResp {
    /// Interpret the policy signal before considering the returned message ID.
    pub fn outcome(&self) -> MailDraftSendOutcome<'_> {
        if let Some(data) = &self.data {
            if let Some(block) = &data.automation_send_disable {
                return MailDraftSendOutcome::Disabled(block);
            }
            if let Some(id) = data
                .message_id
                .as_deref()
                .filter(|id| !id.trim().is_empty())
            {
                return MailDraftSendOutcome::Accepted(id);
            }
        }
        MailDraftSendOutcome::Unknown
    }

    /// True only for an accepted submission. Delivery is checked separately.
    pub fn success(&self) -> bool {
        matches!(self.outcome(), MailDraftSendOutcome::Accepted(_))
    }
}

/// Draft operations require a user token. Use an address or `me` for the primary mailbox.
/// Reads use the configured retry policy. Writes never retry or follow redirects.
pub struct UserMailboxDraftResource<'a> {
    pub(super) config: &'a Config,
}

#[derive(Serialize)]
struct DraftBody {
    raw: String,
}

impl DraftBody {
    fn from_eml(eml: &[u8]) -> Result<Self, LarkError> {
        // The limit applies before Base64URL encoding.
        if eml.is_empty() || eml.len() > 75 * 1024 * 1024 / 2 {
            return Err(LarkError::IllegalParam(
                "expected a nonempty EML up to 37.5 MiB".into(),
            ));
        }
        Ok(Self {
            raw: URL_SAFE.encode(eml),
        })
    }
}

impl<'a> UserMailboxDraftResource<'a> {
    fn request<'b>(
        &'b self,
        method: http::Method,
        path: &'static str,
        mailbox: &str,
        option: &'b RequestOption,
    ) -> Result<RestRequest<'b>, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("user_mailbox_id", mailbox)?;
        let write = method != http::Method::GET;
        let request = RestRequest::new(
            self.config,
            method,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", mailbox);
        Ok(if write {
            request.without_replay()
        } else {
            request
        })
    }

    /// List one page with `mail:user_mailbox.message:readonly`. Page size is 1–100
    /// (default 20). Pass the original continuation without URL encoding.
    pub async fn list(
        &self,
        mailbox: &str,
        page: PageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListUserMailboxDraftResp, LarkError> {
        if page
            .page_size
            .is_some_and(|size| !(1..=100).contains(&size))
            || page.page_token.is_some_and(str::is_empty)
        {
            return Err(LarkError::IllegalParam(
                "invalid draft page size or token".into(),
            ));
        }
        self.request(
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts",
            mailbox,
            option,
        )?
        .page_query(page)
        .send_v2_response::<ListUserMailboxDraftRespData, ListUserMailboxDraftResp>()
        .await
    }

    /// Traverse draft ID pages lazily from the supplied cursor or the beginning.
    pub fn list_pages<'b>(
        &self,
        mailbox: &'b str,
        page: PageQuery<'b>,
        option: &'b RequestOption,
    ) -> MailDraftPages<'b>
    where
        'a: 'b,
    {
        MailDraftPages {
            resource: UserMailboxDraftResource {
                config: self.config,
            },
            mailbox,
            page_size: page.page_size,
            option,
            cursor: SearchCursor::new(page.page_token),
        }
    }

    /// Read a draft with `mail:user_mailbox.message:readonly`. Pass `None` to omit
    /// the format and use the default full message.
    pub async fn get(
        &self,
        mailbox: &str,
        draft_id: &str,
        format: Option<MailDraftFormat>,
        option: &RequestOption,
    ) -> Result<MailDraftResp, LarkError> {
        validate_path_id("draft_id", draft_id)?;
        let format = format.map(|value| match value {
            MailDraftFormat::Metadata => "metadata",
            MailDraftFormat::Full => "full",
            MailDraftFormat::Raw => "raw",
        });
        self.request(
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts/:draft_id",
            mailbox,
            option,
        )?
        .path_param("draft_id", draft_id)
        .query("format", format)
        .send_v2_response::<MailDraftData, MailDraftResp>()
        .await
    }

    /// Create a draft with `mail:user_mailbox.message:modify`. Supply complete
    /// unencoded EML bytes (up to 37.5 MiB). The SDK applies Base64URL once.
    pub async fn create(
        &self,
        mailbox: &str,
        eml: &[u8],
        option: &RequestOption,
    ) -> Result<MailDraftResp, LarkError> {
        self.request(
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts",
            mailbox,
            option,
        )?
        .json_body(&DraftBody::from_eml(eml)?)?
        .send_v2_response::<MailDraftData, MailDraftResp>()
        .await
    }

    /// Replace the entire draft, including recipients and attachments. Supply
    /// unencoded EML as in [Self::create]. Requires `mail:user_mailbox.message:modify`.
    pub async fn update(
        &self,
        mailbox: &str,
        draft_id: &str,
        eml: &[u8],
        option: &RequestOption,
    ) -> Result<MailDraftResp, LarkError> {
        validate_path_id("draft_id", draft_id)?;
        self.request(
            http::Method::PUT,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts/:draft_id",
            mailbox,
            option,
        )?
        .path_param("draft_id", draft_id)
        .json_body(&DraftBody::from_eml(eml)?)?
        .send_v2_response::<MailDraftData, MailDraftResp>()
        .await
    }

    /// Permanently delete one draft with `mail:user_mailbox.message:modify`.
    pub async fn delete(
        &self,
        mailbox: &str,
        draft_id: &str,
        option: &RequestOption,
    ) -> Result<MailDraftActionResp, LarkError> {
        validate_path_id("draft_id", draft_id)?;
        let request = self.request(
            http::Method::DELETE,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts/:draft_id",
            mailbox,
            option,
        )?;
        send_action(request.path_param("draft_id", draft_id)).await
    }

    /// Send or schedule one draft with `mail:user_mailbox.message:send`.
    /// Check the returned outcome. This never polls for delivery.
    pub async fn send(
        &self,
        mailbox: &str,
        draft_id: &str,
        when: MailDraftSendTime,
        option: &RequestOption,
    ) -> Result<SendUserMailboxDraftResp, LarkError> {
        validate_path_id("draft_id", draft_id)?;
        let request = self.request(
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/drafts/:draft_id/send",
            mailbox,
            option,
        )?;
        let mut request = request.path_param("draft_id", draft_id);
        if let MailDraftSendTime::At(seconds) = when {
            if seconds < time::OffsetDateTime::now_utc().unix_timestamp() + 300 {
                return Err(LarkError::IllegalParam(
                    "schedule at least five minutes ahead".into(),
                ));
            }
            request = request.json_body(&serde_json::json!({"send_time": seconds.to_string()}))?;
        }
        let (api_resp, raw) = request.send::<SendUserMailboxDraftRespData>().await?;
        Ok(SendUserMailboxDraftResp {
            api_resp,
            data: raw.data,
        })
    }

    /// Cancel a scheduled send with `mail:user_mailbox.message:send`. Pass the
    /// message ID returned by [Self::send]. Mail restores the message to drafts.
    pub async fn cancel_scheduled_send(
        &self,
        mailbox: &str,
        message_id: &str,
        option: &RequestOption,
    ) -> Result<MailDraftActionResp, LarkError> {
        validate_path_id("message_id", message_id)?;
        let request = self.request(
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/cancel_scheduled_send",
            mailbox,
            option,
        )?;
        send_action(request.path_param("message_id", message_id)).await
    }
}

/// A lazy, resumable walk over a mailbox's drafts.
#[must_use]
pub struct MailDraftPages<'a> {
    resource: UserMailboxDraftResource<'a>,
    mailbox: &'a str,
    page_size: Option<i32>,
    option: &'a RequestOption,
    cursor: SearchCursor,
}

impl MailDraftPages<'_> {
    /// Cursor to resume from, including after a failed request.
    pub fn next_page_token(&self) -> Option<&str> {
        self.cursor.token()
    }

    /// Fetch one page. Missing or repeated continuations terminate traversal.
    pub async fn next(&mut self) -> Result<Option<ListUserMailboxDraftResp>, LarkError> {
        if self.cursor.done() {
            return Ok(None);
        }
        let page = PageQuery::from_parts(self.page_size, self.cursor.token());
        let response = self.resource.list(self.mailbox, page, self.option).await?;
        let data = response.data.as_ref();
        let more = data.and_then(|d| d.has_more);
        let token = data.and_then(|d| d.page_token.as_deref());
        self.cursor
            .advance(more == Some(true), continuation(more, token, None))?;
        Ok(Some(response))
    }
}
