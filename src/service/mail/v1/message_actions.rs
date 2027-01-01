//! Label, folder and Trash actions on individual messages and explicit batches.

use serde::Serialize;

use super::messages::{validate_mailbox, validate_message_ids};
use super::{UserMailboxMessageResource, send_action};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id};

/// Changes applied to a message, a batch of messages or a whole conversation.
/// Supply at least one label change or a destination folder.
#[derive(Clone, Copy, Default, Serialize)]
#[must_use]
pub struct MailMessageChanges<'a> {
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    add_label_ids: &'a [&'a str],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    remove_label_ids: &'a [&'a str],
    #[serde(skip_serializing_if = "Option::is_none")]
    add_folder: Option<&'a str>,
}

impl<'a> MailMessageChanges<'a> {
    /// Start with no changes. An empty change set is rejected before sending.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the labels to add, for example `FLAGGED`. Empty slices are omitted.
    pub fn add_label_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.add_label_ids = ids;
        self
    }

    /// Set the labels to remove, for example `UNREAD` to mark mail as read.
    pub fn remove_label_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.remove_label_ids = ids;
        self
    }

    /// Move to a system folder such as `ARCHIVED` or a custom folder ID.
    /// Use the dedicated Trash operations to move mail to Trash.
    pub fn add_folder(mut self, folder: &'a str) -> Self {
        self.add_folder = Some(folder);
        self
    }

    pub(super) fn validate(&self) -> Result<(), LarkError> {
        if self.add_label_ids.is_empty()
            && self.remove_label_ids.is_empty()
            && self.add_folder.is_none()
        {
            return Err(LarkError::missing(
                "modification",
                "expected a label or folder change",
            ));
        }
        if self
            .add_folder
            .is_some_and(|id| id.trim().is_empty() || id.trim().eq_ignore_ascii_case("TRASH"))
        {
            return Err(LarkError::invalid(
                "folder_id",
                "expected a nonblank folder other than Trash",
            ));
        }
        if self
            .add_label_ids
            .iter()
            .chain(self.remove_label_ids)
            .any(|id| id.trim().is_empty())
        {
            return Err(LarkError::missing(
                "label_ids",
                "expected nonblank label IDs",
            ));
        }
        if self
            .add_label_ids
            .iter()
            .any(|id| self.remove_label_ids.contains(id))
        {
            return Err(LarkError::conflict(
                "label_ids",
                "cannot add and remove the same label",
            ));
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct MessageBatch<'a> {
    message_ids: &'a [&'a str],
    #[serde(flatten)]
    changes: Option<&'a MailMessageChanges<'a>>,
}

impl_resp_v2!(MailMessageActionResp, (), redacted);

impl UserMailboxMessageResource<'_> {
    /// Change labels or move one message with `mail:user_mailbox.message:modify`.
    /// Use a mailbox address with a user or tenant token, or `me` with a user
    /// token. Sends once without retries or redirects.
    pub async fn modify(
        &self,
        mailbox: &str,
        message_id: &str,
        changes: &MailMessageChanges<'_>,
        option: &RequestOption,
    ) -> Result<MailMessageActionResp, LarkError> {
        validate_mailbox(self.config, mailbox, option)?;
        validate_path_id("message_id", message_id)?;
        changes.validate()?;
        let request = RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/modify",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .path_param("message_id", message_id)
        .json_body(changes)?;
        send_action(request).await
    }

    /// Apply the same changes to a nonempty batch with the credentials and
    /// scope of [Self::modify]. Sends once without splitting or retrying.
    pub async fn batch_modify(
        &self,
        mailbox: &str,
        message_ids: &[&str],
        changes: &MailMessageChanges<'_>,
        option: &RequestOption,
    ) -> Result<MailMessageActionResp, LarkError> {
        validate_mailbox(self.config, mailbox, option)?;
        validate_message_ids(message_ids)?;
        changes.validate()?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/batch_modify",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .json_body(&MessageBatch {
            message_ids,
            changes: Some(changes),
        })?;
        send_action(request).await
    }

    /// Move one message to Trash with the credentials and scope of
    /// [Self::modify]. Sends once without retries or redirects.
    pub async fn trash(
        &self,
        mailbox: &str,
        message_id: &str,
        option: &RequestOption,
    ) -> Result<MailMessageActionResp, LarkError> {
        validate_mailbox(self.config, mailbox, option)?;
        validate_path_id("message_id", message_id)?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/trash",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .path_param("message_id", message_id);
        send_action(request).await
    }

    /// Move a nonempty batch to Trash with the credentials and scope of
    /// [Self::modify]. Sends once without splitting or retrying.
    pub async fn batch_trash(
        &self,
        mailbox: &str,
        message_ids: &[&str],
        option: &RequestOption,
    ) -> Result<MailMessageActionResp, LarkError> {
        validate_mailbox(self.config, mailbox, option)?;
        validate_message_ids(message_ids)?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/batch_trash",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", mailbox)
        .json_body(&MessageBatch {
            message_ids,
            changes: None,
        })?;
        send_action(request).await
    }
}
