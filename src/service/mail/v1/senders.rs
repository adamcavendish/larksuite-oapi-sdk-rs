//! Personal mailbox allowlists and blocklists.

use serde::{Deserialize, Serialize};

use super::personal_mail_request;
use crate::config::Config;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    PageIteratorState, PageQuery, impl_page_iterator_controls, page_iterator_next,
};

/// An address or domain to add to a personal sender list.
#[derive(Clone, Serialize)]
pub struct UserSenderItem {
    sender: String,
    sender_type: u8,
}
redacted_debug!(UserSenderItem);

impl UserSenderItem {
    /// Match only this complete email address.
    pub fn address(address: impl Into<String>) -> Self {
        Self {
            sender: address.into(),
            sender_type: 1,
        }
    }

    /// Match every sender at this domain.
    pub fn domain(domain: impl Into<String>) -> Self {
        Self {
            sender: domain.into(),
            sender_type: 2,
        }
    }
}

/// One entry the platform could not add or remove.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct UserSenderFailedItem {
    /// Address or domain as submitted.
    pub sender: Option<String>,
    /// Original reason, including unfamiliar codes.
    pub reason_code: Option<String>,
}
redacted_debug!(UserSenderFailedItem);

/// Partial failures from one batch, even on platform success.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct MailSenderBatchData {
    /// Rejected entries. An empty list means all entries succeeded.
    #[serde(default)]
    pub failed_items: Vec<UserSenderFailedItem>,
}
redacted_debug!(MailSenderBatchData);
impl_resp_v2!(MailSenderBatchResp, MailSenderBatchData, redacted);

/// A sender in the personal allowlist or blocklist.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct UserSenderRecord {
    /// Complete address or domain as originally added.
    pub sender: Option<String>,
}
redacted_debug!(UserSenderRecord);

/// One page of sender records, newest first.
#[derive(Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ListUserSenderRespData {
    /// Sender records in server order.
    #[serde(default)]
    pub items: Vec<UserSenderRecord>,
    /// Whether another page is available.
    pub has_more: Option<bool>,
    /// Opaque continuation for the next page.
    pub page_token: Option<String>,
}
redacted_debug!(ListUserSenderRespData);
impl_resp_v2!(ListUserSenderResp, ListUserSenderRespData, redacted);

#[derive(Serialize)]
struct CreateSenders<'a> {
    items: &'a [UserSenderItem],
}

#[derive(Serialize)]
struct RemoveSenders<'a> {
    senders: &'a [&'a str],
}

fn validate_senders<'a>(
    mut senders: impl ExactSizeIterator<Item = &'a str>,
) -> Result<(), LarkError> {
    if !(1..=100).contains(&senders.len()) || senders.any(|sender| sender.trim().is_empty()) {
        return Err(LarkError::out_of_range(
            "senders",
            "expected 1 to 100 nonblank senders",
        ));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum SenderList {
    Allow,
    Blocked,
}

/// Manage the signed-in user's allowed or blocked senders.
#[derive(Clone, Copy)]
pub struct UserMailboxSenderResource<'a> {
    config: &'a Config,
    list: SenderList,
}

impl<'a> UserMailboxSenderResource<'a> {
    pub(super) fn allowed(config: &'a Config) -> Self {
        Self {
            config,
            list: SenderList::Allow,
        }
    }

    pub(super) fn blocked(config: &'a Config) -> Self {
        Self {
            config,
            list: SenderList::Blocked,
        }
    }

    /// Add 1–100 addresses or domains with a user token in a single attempt.
    /// Check `failed_items` before assuming that every entry was accepted.
    pub async fn batch_create(
        &self,
        mailbox: &str,
        items: &[UserSenderItem],
        option: &RequestOption,
    ) -> Result<MailSenderBatchResp, LarkError> {
        validate_senders(items.iter().map(|item| item.sender.as_str()))?;
        match self.list {
            SenderList::Allow => personal_mail_request(
                self.config,
                http::Method::POST,
                "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/allow_senders/batch_create",
                mailbox,
                option,
            ),
            SenderList::Blocked => personal_mail_request(
                self.config,
                http::Method::POST,
                "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/blocked_senders/batch_create",
                mailbox,
                option,
            ),
        }?
        .without_replay()
        .json_body(&CreateSenders { items })?
        .send_v2_response::<MailSenderBatchData, MailSenderBatchResp>()
        .await
    }

    /// Remove 1–100 addresses or domains with a user token in a single attempt.
    /// Check `failed_items` for per-entry failures.
    pub async fn batch_remove(
        &self,
        mailbox: &str,
        senders: &[&str],
        option: &RequestOption,
    ) -> Result<MailSenderBatchResp, LarkError> {
        validate_senders(senders.iter().copied())?;
        match self.list {
            SenderList::Allow => personal_mail_request(
                self.config,
                http::Method::POST,
                "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/allow_senders/batch_remove",
                mailbox,
                option,
            ),
            SenderList::Blocked => personal_mail_request(
                self.config,
                http::Method::POST,
                "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/blocked_senders/batch_remove",
                mailbox,
                option,
            ),
        }?
        .without_replay()
        .json_body(&RemoveSenders { senders })?
        .send_v2_response::<MailSenderBatchData, MailSenderBatchResp>()
        .await
    }

    /// Read one page with a user token. The optional keyword matches a prefix,
    /// with an empty prefix matching all senders. Page size is 1–100 (default 20).
    pub async fn list(
        &self,
        mailbox: &str,
        keyword: Option<&str>,
        page: PageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListUserSenderResp, LarkError> {
        if page
            .page_size
            .is_some_and(|size| !(1..=100).contains(&size))
            || page.page_token.is_some_and(str::is_empty)
        {
            return Err(LarkError::invalid(
                "pagination",
                "invalid sender page size or token",
            ));
        }
        match self.list {
            SenderList::Allow => personal_mail_request(
                self.config,
                http::Method::GET,
                "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/allow_senders",
                mailbox,
                option,
            ),
            SenderList::Blocked => personal_mail_request(
                self.config,
                http::Method::GET,
                "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/blocked_senders",
                mailbox,
                option,
            ),
        }?
        .query("keyword", keyword)
        .page_query(page)
        .send_v2_response::<ListUserSenderRespData, ListUserSenderResp>()
        .await
    }

    /// Traverse senders lazily, retaining the mailbox, user and prefix across pages.
    pub fn list_by_iterator<'b>(
        &self,
        mailbox: &'b str,
        keyword: Option<&'b str>,
        page: PageQuery<'b>,
        option: &'b RequestOption,
    ) -> ListUserSenderIterator<'b>
    where
        'a: 'b,
    {
        ListUserSenderIterator {
            resource: *self,
            mailbox,
            keyword,
            page,
            option,
            state: PageIteratorState::default().with_page_token(page.page_token.map(str::to_owned)),
        }
    }
}

/// Lazy sender list. Limits count individual senders.
#[must_use]
pub struct ListUserSenderIterator<'a> {
    resource: UserMailboxSenderResource<'a>,
    mailbox: &'a str,
    keyword: Option<&'a str>,
    page: PageQuery<'a>,
    option: &'a RequestOption,
    state: PageIteratorState<UserSenderRecord>,
}
impl_page_iterator_controls!(ListUserSenderIterator);

impl ListUserSenderIterator<'_> {
    /// Yield one sender, fetching another page only if necessary.
    pub async fn next(&mut self) -> Result<Option<UserSenderRecord>, LarkError> {
        page_iterator_next!(self.state, token, {
            let data = self
                .resource
                .list(
                    self.mailbox,
                    self.keyword,
                    self.page.page_token(token),
                    self.option,
                )
                .await?
                .data
                .unwrap_or_default();
            Ok((Some(data.items), data.page_token, data.has_more))
        })
    }
}
