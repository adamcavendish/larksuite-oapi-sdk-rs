//! User-scoped mailbox searches with explicit continuation.

use serde::{Deserialize, Serialize};

use super::{ResponseMailAddress, UserMailboxResource};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{PageQuery, RestRequest, validate_path_id, validate_user_json};
use crate::service::search_cursor::{SearchCursor, continuation};
use crate::service::search_filter::TimeRange;

/// Search one mailbox by keyword, filters or both.
#[derive(Clone, Copy, Serialize)]
#[must_use]
pub struct SearchUserMailboxQuery<'a> {
    #[serde(skip)]
    mailbox: &'a str,
    #[serde(skip)]
    page: PageQuery<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<MailSearchFilter<'a>>,
}

#[derive(Clone, Copy, Default, Serialize)]
struct MailSearchFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cc: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bcc: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subject: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    has_attachment: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_unread: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    create_time: Option<TimeRange<'a>>,
}

impl<'a> SearchUserMailboxQuery<'a> {
    /// Search a mailbox address or the current user's mailbox (`me`).
    pub fn new(mailbox: &'a str) -> Self {
        Self {
            mailbox,
            page: PageQuery::new(),
            query: None,
            filter: None,
        }
    }

    /// Search for up to 50 Unicode characters. Omit for filter-only searches.
    pub fn query(mut self, value: &'a str) -> Self {
        self.query = Some(value);
        self
    }

    /// Match sender names or addresses.
    pub fn from(mut self, values: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().from = Some(values);
        self
    }

    /// Match recipient names or addresses.
    pub fn to(mut self, values: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().to = Some(values);
        self
    }

    /// Match copied recipients by name or address.
    pub fn cc(mut self, values: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().cc = Some(values);
        self
    }

    /// Match blind copied recipients by name or address.
    pub fn bcc(mut self, values: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().bcc = Some(values);
        self
    }

    /// Search within the subject.
    pub fn subject(mut self, value: &'a str) -> Self {
        self.filter.get_or_insert_default().subject = Some(value);
        self
    }

    /// Match system or custom folder names, including `parent/child`.
    pub fn folders(mut self, values: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().folder = Some(values);
        self
    }

    /// Match custom label names, including `parent/child`.
    pub fn labels(mut self, values: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().label = Some(values);
        self
    }

    /// Send the attachment filter, preserving an explicit false.
    pub fn has_attachment(mut self, value: bool) -> Self {
        self.filter.get_or_insert_default().has_attachment = Some(value);
        self
    }

    /// Send the unread filter, preserving an explicit false.
    pub fn is_unread(mut self, value: bool) -> Self {
        self.filter.get_or_insert_default().is_unread = Some(value);
        self
    }

    /// Filter by receipt time in RFC 3339 with offsets. Keep the range within a year.
    pub fn received_between(mut self, start: &'a str, end: &'a str) -> Self {
        self.filter.get_or_insert_default().create_time = Some(TimeRange {
            start_time: Some(start),
            end_time: Some(end),
        });
        self
    }

    /// Set a page size (1–15, default 15) and optional opaque continuation.
    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        validate_path_id("user_mailbox_id", self.mailbox)?;
        if self.page.page_size.is_some_and(|n| !(1..=15).contains(&n))
            || self.page.page_token.is_some_and(str::is_empty)
        {
            return Err(LarkError::invalid(
                "pagination",
                "invalid mailbox search pagination",
            ));
        }
        if self.query.is_some_and(|q| q.chars().count() > 50)
            || (self.query.is_none_or(|q| q.trim().is_empty()) && self.filter.is_none())
        {
            return Err(LarkError::missing(
                "keyword",
                "expected a keyword of up to 50 characters or a filter",
            ));
        }
        if let Some(f) = self.filter {
            for values in [f.from, f.to, f.cc, f.bcc, f.folder, f.label]
                .into_iter()
                .flatten()
            {
                if values.is_empty() || values.iter().any(|v| v.trim().is_empty()) {
                    return Err(LarkError::invalid(
                        "filters",
                        "expected nonblank mailbox filter values",
                    ));
                }
            }
            if f.subject.is_some_and(|v| v.trim().is_empty()) {
                return Err(LarkError::missing("subject", "blank subject filter"));
            }
            if let Some(range) = f.create_time {
                range.validate("receipt time")?;
            }
        }
        Ok(())
    }
}

/// Metadata supplied with a mailbox search hit.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct MailSearchMeta {
    /// Subject as returned by search.
    pub title: Option<String>,
    /// Conversation ID.
    pub thread_id: Option<String>,
    /// Receipt time as supplied by the service.
    pub create_time: Option<String>,
    /// Message ID for single or batch reads.
    pub message_biz_id: Option<String>,
    /// Sender, subject to the user's permissions.
    pub from: Option<ResponseMailAddress>,
    /// Optional Base64URL plain text when included in search results.
    pub body_plain_text: Option<String>,
    /// Optional Base64URL HTML when included in search results.
    pub body_html: Option<String>,
    /// App link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_link: Option<String>,
}

/// A search result without any implicit message lookup.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct MailSearchItem {
    /// Search hit ID. Use `meta_data.message_biz_id` to read the message.
    pub id: Option<String>,
    /// Untrusted display snippet, including any highlight tags.
    pub display_info: Option<String>,
    /// Available message metadata.
    pub meta_data: Option<MailSearchMeta>,
}

/// One page of mailbox search results in service order.
#[derive(Clone, Debug, Deserialize)]
#[non_exhaustive]
pub struct SearchUserMailboxRespData {
    /// Hits, possibly empty even when a continuation is present.
    pub items: Option<Vec<MailSearchItem>>,
    /// Total matches reported by search.
    pub total: Option<i64>,
    /// Whether the service has another page.
    pub has_more: Option<bool>,
    /// Opaque continuation.
    pub page_token: Option<String>,
    /// Per-page notice, such as truncation or incomplete results.
    pub notice: Option<String>,
}

impl SearchUserMailboxRespData {
    /// Get the nonempty continuation when another page is available.
    pub fn next_page_token(&self) -> Option<&str> {
        continuation(self.has_more, self.page_token.as_deref(), None)
    }
}

impl_resp_v2!(SearchUserMailboxResp, SearchUserMailboxRespData, redacted);

impl<'a> UserMailboxResource<'a> {
    /// Search one page with a user token and `mail:user_mailbox.message:readonly`.
    /// Normal retries apply. This never fetches additional messages.
    pub async fn search(
        &self,
        query: &SearchUserMailboxQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchUserMailboxResp, LarkError> {
        validate_user_json(self.config, option)?;
        query.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/search",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", query.mailbox)
        .page_query(query.page)
        .json_body(query)?
        .send_v2_response::<SearchUserMailboxRespData, SearchUserMailboxResp>()
        .await
    }

    /// Lazily traverse search results from the supplied cursor or the first page.
    pub fn search_pages<'b>(
        &self,
        query: SearchUserMailboxQuery<'b>,
        option: &'b RequestOption,
    ) -> MailSearchPages<'b>
    where
        'a: 'b,
    {
        MailSearchPages {
            resource: UserMailboxResource {
                config: self.config,
            },
            query,
            option,
            cursor: SearchCursor::new(query.page.page_token),
        }
    }
}

/// A user-scoped, resumable traversal that preserves per-page notices.
#[must_use]
pub struct MailSearchPages<'a> {
    resource: UserMailboxResource<'a>,
    query: SearchUserMailboxQuery<'a>,
    option: &'a RequestOption,
    cursor: SearchCursor,
}

impl MailSearchPages<'_> {
    /// Cursor for the next request, including after a failed fetch.
    pub fn next_page_token(&self) -> Option<&str> {
        self.cursor.token()
    }

    /// Fetch one page. Missing or repeated continuations stop traversal with
    /// an error. A failed request leaves its cursor available for retry.
    pub async fn next(&mut self) -> Result<Option<SearchUserMailboxResp>, LarkError> {
        if self.cursor.done() {
            return Ok(None);
        }
        let mut query = self.query;
        query.page.page_token = self.cursor.token();
        let response = self.resource.search(&query, self.option).await?;
        let page = response.data.as_ref();
        self.cursor.advance(
            page.is_some_and(|p| p.has_more == Some(true)),
            page.and_then(SearchUserMailboxRespData::next_page_token),
        )?;
        Ok(Some(response))
    }
}
