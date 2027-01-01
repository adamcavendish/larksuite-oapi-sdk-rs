//! Contact v3 user search.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::UserResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};

/// Search by keyword, by filters, or both. Leave a boolean filter unset to
/// ignore it. An explicit `false` is sent as a filter value.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct SearchUserQuery<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    query: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<UserFilter<'a>>,
    #[serde(skip)]
    page_size: i32,
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
struct UserFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    user_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_resigned: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    has_contact: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exclude_outer_contact: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    has_enterprise_email: Option<bool>,
}

impl Default for SearchUserQuery<'_> {
    fn default() -> Self {
        Self {
            query: None,
            filter: None,
            page_size: 20,
        }
    }
}

impl<'a> SearchUserQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set a keyword of up to 50 Unicode characters. Blank input clears it.
    pub fn query(mut self, keyword: &'a str) -> Self {
        let keyword = keyword.trim();
        self.query = (!keyword.is_empty()).then_some(keyword);
        self
    }

    /// Restrict the search to 1–100 open IDs (`ou_…`).
    pub fn user_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().user_ids = Some(ids);
        self
    }

    /// Filter by whether users have left the organization.
    pub fn is_resigned(mut self, value: bool) -> Self {
        self.filter.get_or_insert_default().is_resigned = Some(value);
        self
    }

    /// Filter by whether the caller has chatted with the user.
    pub fn has_contact(mut self, value: bool) -> Self {
        self.filter.get_or_insert_default().has_contact = Some(value);
        self
    }

    /// Set the external contact exclusion filter.
    pub fn exclude_outer_contact(mut self, value: bool) -> Self {
        self.filter.get_or_insert_default().exclude_outer_contact = Some(value);
        self
    }

    /// Filter by whether users have an enterprise email address.
    pub fn has_enterprise_email(mut self, value: bool) -> Self {
        self.filter.get_or_insert_default().has_enterprise_email = Some(value);
        self
    }

    /// Request 1–30 results. The SDK defaults to 20.
    pub fn page_size(mut self, size: i32) -> Self {
        self.page_size = size;
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.query.is_none() && self.filter.is_none() {
            return Err(LarkError::missing(
                "query",
                "a query or user filter is required",
            ));
        }
        if self.query.is_some_and(|q| q.chars().count() > 50) {
            return Err(LarkError::out_of_range(
                "query",
                "query must contain at most 50 characters",
            ));
        }
        if let Some(ids) = self.filter.and_then(|filter| filter.user_ids)
            && (!(1..=100).contains(&ids.len())
                || ids.iter().any(|id| {
                    !id.starts_with("ou_") || id.len() == 3 || id.contains(char::is_whitespace)
                }))
        {
            return Err(LarkError::out_of_range(
                "user_ids",
                "user_ids must contain 1 to 100 open IDs",
            ));
        }
        if !(1..=30).contains(&self.page_size) {
            return Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 30",
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SearchUserMetadata {
    pub i18n_names: Option<HashMap<String, String>>,
    pub mail_address: Option<String>,
    pub enterprise_mail_address: Option<String>,
    pub is_registered: Option<bool>,
    pub chat_id: Option<String>,
    pub is_cross_tenant: Option<bool>,
    /// The user's personal signature.
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SearchUserItem {
    pub id: Option<String>,
    /// Original display text, including line breaks and `<h>…</h>` highlights.
    pub display_info: Option<String>,
    pub meta_data: Option<SearchUserMetadata>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SearchUserRespData {
    pub items: Option<Vec<SearchUserItem>>,
    pub has_more: Option<bool>,
    /// Opaque server value. Search does not automatically fetch more results.
    pub page_token: Option<String>,
    /// Server guidance, including any query truncation notice.
    pub notice: Option<String>,
}

impl_resp!(SearchUserResp, SearchUserRespData);

impl UserResource<'_> {
    /// Search contacts with a user access token and `contact:user:search`.
    /// When `has_more` is true, narrow the keyword or add filters.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::contact::SearchUserQuery;
    /// # async fn example(client: &LarkClient, token: String) -> Result<(), LarkError> {
    /// let option = RequestOption { user_access_token: Some(token), ..Default::default() };
    /// let query = SearchUserQuery::new()
    ///     .query("张三")
    ///     .has_contact(true)
    ///     .exclude_outer_contact(true)
    ///     .page_size(20);
    /// let response = client.contact().user.search(&query, &option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn search(
        &self,
        query: &SearchUserQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchUserResp, LarkError> {
        validate_user_json(self.config, option)?;
        query.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/contact/v3/users/search",
            vec![AccessTokenType::User],
            option,
        )
        .query("page_size", query.page_size)
        .json_body(query)?
        .send_response::<SearchUserRespData, SearchUserResp>()
        .await
    }
}
