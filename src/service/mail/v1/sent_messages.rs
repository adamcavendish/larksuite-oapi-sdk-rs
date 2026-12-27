//! Submit a recall once and read its asynchronous result separately.

use serde::Deserialize;

use super::messages::validate_mailbox;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{RestRequest, validate_path_id};

/// Original fields returned when requesting a recall.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct RecallUserMailboxSentMessageRespData {
    /// Submission status, including any future service values.
    pub recall_status: Option<String>,
    /// Why Mail refused the recall, when supplied.
    pub recall_restriction_reason: Option<String>,
}
redacted_debug!(RecallUserMailboxSentMessageRespData);

/// Whether Mail accepted the request. Recipient results arrive separately.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub enum MailRecallOutcome<'a> {
    /// Mail accepted the recall for processing.
    Accepted,
    /// Mail refused the recall, with an optional restriction reason.
    Unavailable(Option<&'a str>),
    /// The status was absent or unrecognized. Check progress before acting.
    Unknown,
}

/// Response to a recall request. Check [Self::outcome] even on HTTP 200.
#[derive(Clone)]
#[non_exhaustive]
pub struct RecallUserMailboxSentMessageResp {
    /// Original HTTP response. Keep its contents private.
    pub api_resp: ApiResp,
    /// Status and optional restriction reason as returned by Mail.
    pub data: Option<RecallUserMailboxSentMessageRespData>,
}
redacted_debug!(RecallUserMailboxSentMessageResp);

impl RecallUserMailboxSentMessageResp {
    /// Interpret the submission status independently of the platform code.
    pub fn outcome(&self) -> MailRecallOutcome<'_> {
        let Some(data) = &self.data else {
            return MailRecallOutcome::Unknown;
        };
        match data.recall_status.as_deref() {
            Some("available") => MailRecallOutcome::Accepted,
            Some("unavailable") => {
                MailRecallOutcome::Unavailable(data.recall_restriction_reason.as_deref())
            }
            _ => MailRecallOutcome::Unknown,
        }
    }

    /// True only for an accepted request. Check progress for actual results.
    pub fn success(&self) -> bool {
        matches!(self.outcome(), MailRecallOutcome::Accepted)
    }
}

/// Recall progress for one recipient or mailing list.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct RecallDetailItem {
    /// Recipient email address.
    pub recipient_address: Option<String>,
    /// Recipient display name.
    pub recipient_name: Option<String>,
    /// Recipient status, such as `success`, `fail` or `processing`.
    pub status: Option<String>,
    /// Reason for a recipient failure, if supplied.
    pub fail_reason: Option<String>,
    /// Whether this address represents a mailing list.
    pub is_mailing_list: Option<bool>,
    /// Successful recalls within the mailing list.
    pub mailing_list_success_count: Option<u32>,
    /// Failed recalls within the mailing list.
    pub mailing_list_failure_count: Option<u32>,
    /// Mailing list completion percentage (0–100).
    pub mailing_list_finish_percent: Option<u32>,
}
redacted_debug!(RecallDetailItem);

/// One snapshot of an asynchronous recall.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct GetRecallDetailUserMailboxSentMessageRespData {
    /// Overall progress, such as `in_progress` or `done`.
    pub recall_status: Option<String>,
    /// Final result when done, such as `all_success`, `all_fail` or `some_fail`.
    pub recall_result: Option<String>,
    /// Recipients for whom recall succeeded.
    pub success_count: Option<u32>,
    /// Recipients for whom recall failed.
    pub failure_count: Option<u32>,
    /// Recipients still being processed.
    pub processing_count: Option<u32>,
    /// Per-recipient details in service order, when supplied.
    pub items: Option<Vec<RecallDetailItem>>,
}
redacted_debug!(GetRecallDetailUserMailboxSentMessageRespData);
impl_resp_v2!(
    GetRecallDetailUserMailboxSentMessageResp,
    GetRecallDetailUserMailboxSentMessageRespData,
    redacted
);

/// Recall delivered mail with a user or tenant token. Use the mailbox
/// address, or `me` with a user token, and the original business message ID.
pub struct UserMailboxSentMessageResource<'a> {
    pub(super) config: &'a Config,
}

impl UserMailboxSentMessageResource<'_> {
    /// Submit once with `mail:user_mailbox.message:modify`, without retries
    /// or redirects. On an uncertain outcome, use [Self::get_recall_detail].
    pub async fn recall(
        &self,
        user_mailbox_id: &str,
        message_id: &str,
        option: &RequestOption,
    ) -> Result<RecallUserMailboxSentMessageResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("message_id", message_id)?;
        let (api_resp, raw) = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/recall",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("message_id", message_id)
        .without_replay()
        .send::<RecallUserMailboxSentMessageRespData>()
        .await?;
        Ok(RecallUserMailboxSentMessageResp {
            api_resp,
            data: raw.data,
        })
    }

    /// Read progress with `mail:user_mailbox.message:readonly`. Normal GET
    /// retries apply. This never polls or initiates a recall.
    pub async fn get_recall_detail(
        &self,
        user_mailbox_id: &str,
        message_id: &str,
        option: &RequestOption,
    ) -> Result<GetRecallDetailUserMailboxSentMessageResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("message_id", message_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/recall",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("message_id", message_id)
        .send_v2_response::<GetRecallDetailUserMailboxSentMessageRespData, GetRecallDetailUserMailboxSentMessageResp>()
        .await
    }
}
