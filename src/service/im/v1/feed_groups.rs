use serde::{Deserialize, Serialize};

use super::V1;
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::ChatId;
use crate::req::RequestOption;
use crate::service::common::{
    EmptyResp, PageQuery, RestRequest, validate_path_id, validate_user_json,
};

mod rules;
use rules::Rules;
pub use rules::*;

/// A manually managed group or a group whose membership follows rules.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct CreateFeedGroup<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    pub name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    rules: Option<Rules<'a>>,
}

impl<'a> CreateFeedGroup<'a> {
    pub fn normal(name: &'a str) -> Self {
        Self {
            kind: "normal",
            name,
            rules: None,
        }
    }

    pub fn rule(name: &'a str, rules: &'a [FeedGroupRule]) -> Self {
        Self {
            kind: "rule",
            name,
            rules: Some(Rules { rules }),
        }
    }
}

#[derive(Serialize)]
struct CreateBody<'a> {
    feed_group_creator: &'a CreateFeedGroup<'a>,
}

/// Change the name, replace the rules, or do both in one call.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct UpdateFeedGroup<'a> {
    pub name: Option<&'a str>,
    pub rules: Option<&'a [FeedGroupRule]>,
}

impl<'a> UpdateFeedGroup<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn name(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }

    /// Pass an empty slice to clear rules. Omit this call to leave them intact.
    pub fn rules(mut self, rules: &'a [FeedGroupRule]) -> Self {
        self.rules = Some(rules);
        self
    }

    fn body(&self) -> Result<UpdateBody<'a>, LarkError> {
        let update_fields: &[u8] = match (self.name, self.rules) {
            (Some(_), Some(_)) => &[1, 2],
            (Some(_), None) => &[1],
            (None, Some(_)) => &[2],
            (None, None) => {
                return Err(LarkError::missing("rules", "a name or rules are required"));
            }
        };
        Ok(UpdateBody {
            feed_group_updater: Updater {
                name: self.name,
                rules: self.rules.map(|rules| Rules { rules }),
                update_fields,
            },
        })
    }
}

#[derive(Serialize)]
struct UpdateBody<'a> {
    feed_group_updater: Updater<'a>,
}

#[derive(Serialize)]
struct Updater<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rules: Option<Rules<'a>>,
    update_fields: &'static [u8],
}

#[derive(Serialize)]
struct QueryGroupsBody<'a> {
    group_ids: &'a [&'a str],
}

#[derive(Serialize)]
struct ChatItem<'a> {
    feed_id: &'a ChatId,
    feed_type: &'static str,
}

#[derive(Serialize)]
struct ItemsBody<'a> {
    items: Vec<ChatItem<'a>>,
}

impl<'a> ItemsBody<'a> {
    fn chats(chat_ids: &'a [ChatId]) -> Result<Self, LarkError> {
        if chat_ids.is_empty() {
            return Err(LarkError::missing(
                "chat_ids",
                "at least one chat ID is required",
            ));
        }
        Ok(Self {
            items: chat_ids
                .iter()
                .map(|feed_id| ChatItem {
                    feed_id,
                    feed_type: "chat",
                })
                .collect(),
        })
    }
}

/// Single-page query for groups or their members. Both time bounds are Unix milliseconds.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct FeedGroupListQuery<'a> {
    pub page: PageQuery<'a>,
    pub start_time: Option<i64>,
    pub end_time: Option<i64>,
}

impl<'a> FeedGroupListQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Both lists support 1 to 50 results per page. The SDK defaults to 50.
    pub fn page(mut self, page: PageQuery<'a>) -> Self {
        self.page = page;
        self
    }

    pub fn start_time(mut self, millis: i64) -> Self {
        self.start_time = Some(millis);
        self
    }

    pub fn end_time(mut self, millis: i64) -> Self {
        self.end_time = Some(millis);
        self
    }

    fn page_size(&self) -> Result<i32, LarkError> {
        match self.page.page_size.unwrap_or(50) {
            size @ 1..=50 => Ok(size),
            _ => Err(LarkError::out_of_range(
                "page_size",
                "page_size must be between 1 and 50",
            )),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CreateFeedGroupRespData {
    pub group_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FeedGroup {
    pub group_id: Option<String>,
    #[serde(rename = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    pub rules: Option<FeedGroupRules>,
    pub update_time: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FeedGroupsRespData {
    pub groups: Option<Vec<FeedGroup>>,
    pub deleted_groups: Option<Vec<FeedGroup>>,
    pub has_more: Option<bool>,
    pub page_token: Option<String>,
}

impl FeedGroupsRespData {
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FeedGroupItem {
    pub feed_id: Option<String>,
    pub feed_type: Option<String>,
    /// Unix milliseconds encoded as a decimal string.
    pub update_time: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FeedGroupItemsRespData {
    pub items: Option<Vec<FeedGroupItem>>,
    pub deleted_items: Option<Vec<FeedGroupItem>>,
    pub has_more: Option<bool>,
    pub page_token: Option<String>,
}

impl FeedGroupItemsRespData {
    pub fn next_page_token(&self) -> Option<&str> {
        self.page_token
            .as_deref()
            .filter(|token| self.has_more == Some(true) && !token.is_empty())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FailedFeedGroupItem {
    pub item: Option<FeedGroupItem>,
    pub error_code: Option<i64>,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ChangeFeedGroupItemsRespData {
    pub failed_items: Option<Vec<FailedFeedGroupItem>>,
}

impl_resp!(CreateFeedGroupResp, CreateFeedGroupRespData, redacted);
impl_resp!(FeedGroupsResp, FeedGroupsRespData, redacted);
impl_resp!(FeedGroupItemsResp, FeedGroupItemsRespData, redacted);
impl_resp!(
    ChangeFeedGroupItemsResp,
    ChangeFeedGroupItemsRespData,
    redacted
);

/// The caller's feed groups. Reads require `im:feed_group_v1:read`, writes
/// require `im:feed_group_v1:write`. All methods require a user access token.
/// Each write is sent once. Check membership or group state before retrying
/// if the result is uncertain.
pub struct FeedGroupsResource<'a> {
    config: &'a Config,
}

impl<'a> V1<'a> {
    /// Access the current user's feed groups and their chat membership.
    pub fn feed_groups(&self) -> FeedGroupsResource<'a> {
        FeedGroupsResource {
            config: self.chat.config,
        }
    }
}

impl FeedGroupsResource<'_> {
    /// Create a normal or rule-based group. For rules referencing users,
    /// `user_id_type` can be `open_id`, `union_id` or `user_id`.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::im::{CreateFeedGroup, FeedGroupRule, FeedGroupRuleItem};
    /// # async fn example(client: &LarkClient, token: String) -> Result<(), LarkError> {
    /// let option = RequestOption { user_access_token: Some(token), ..Default::default() };
    /// let rules = [FeedGroupRule::new("add", "match_all", vec![
    ///     FeedGroupRuleItem::keyword("contain", "release"),
    ///     FeedGroupRuleItem::chat_type("is", "group"),
    /// ])];
    /// let group = CreateFeedGroup::rule("Releases", &rules);
    /// let created = client.im().feed_groups().create(&group, None, &option).await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn create(
        &self,
        group: &CreateFeedGroup<'_>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateFeedGroupResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v1/groups",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .json_body(&CreateBody {
            feed_group_creator: group,
        })?
        .without_replay()
        .send_response::<CreateFeedGroupRespData, CreateFeedGroupResp>()
        .await
    }

    /// Apply only the fields specified by [`UpdateFeedGroup`].
    pub async fn update(
        &self,
        feed_group_id: &str,
        changes: &UpdateFeedGroup<'_>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("feed_group_id", feed_group_id)?;
        RestRequest::new(
            self.config,
            http::Method::PUT,
            "/open-apis/im/v1/groups/:feed_group_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("feed_group_id", feed_group_id)
        .query("user_id_type", user_id_type)
        .json_body(&changes.body()?)?
        .without_replay()
        .send_empty()
        .await
    }

    /// Delete the specified feed group.
    pub async fn delete(
        &self,
        feed_group_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("feed_group_id", feed_group_id)?;
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/im/v1/groups/:feed_group_id",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("feed_group_id", feed_group_id)
        .without_replay()
        .send_empty()
        .await
    }

    /// Retrieve live and soft-deleted groups by ID without listing every group.
    pub async fn batch_query(
        &self,
        group_ids: &[&str],
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<FeedGroupsResp, LarkError> {
        validate_user_json(self.config, option)?;
        if group_ids.is_empty() {
            return Err(LarkError::missing(
                "group_ids",
                "at least one group ID is required",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v1/groups/batch_query",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .json_body(&QueryGroupsBody { group_ids })?
        .send_response::<FeedGroupsRespData, FeedGroupsResp>()
        .await
    }

    /// Fetch one page. Process both `groups` and `deleted_groups` before advancing.
    ///
    /// ```no_run
    /// # use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    /// use larksuite_oapi_sdk_rs::service::im::FeedGroupListQuery;
    /// # async fn example(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
    /// let groups = client.im().feed_groups();
    /// let query = FeedGroupListQuery::new().start_time(1767196800000);
    /// let first = groups.list(&query, option).await?;
    /// if let Some(cursor) = first.data.as_ref().and_then(|page| page.next_page_token()) {
    ///     let next = query.page(query.page.page_token(cursor));
    ///     let second = groups.list(&next, option).await?;
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn list(
        &self,
        query: &FeedGroupListQuery<'_>,
        option: &RequestOption,
    ) -> Result<FeedGroupsResp, LarkError> {
        validate_user_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/groups",
            vec![AccessTokenType::User],
            option,
        )
        .query("page_size", query.page_size()?)
        // The groups endpoint requires page_token even on the first page.
        .query("page_token", query.page.page_token.unwrap_or_default())
        .query("start_time", query.start_time)
        .query("end_time", query.end_time)
        .send_response::<FeedGroupsRespData, FeedGroupsResp>()
        .await
    }

    /// Fetch one page of live and soft-deleted items. The SDK returns chat
    /// IDs directly without requesting chat names or additional scopes.
    pub async fn list_item(
        &self,
        feed_group_id: &str,
        query: &FeedGroupListQuery<'_>,
        option: &RequestOption,
    ) -> Result<FeedGroupItemsResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("feed_group_id", feed_group_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/groups/:feed_group_id/list_item",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("feed_group_id", feed_group_id)
        .query("page_size", query.page_size()?)
        .query(
            "page_token",
            query.page.page_token.filter(|token| !token.is_empty()),
        )
        .query("start_time", query.start_time)
        .query("end_time", query.end_time)
        .send_response::<FeedGroupItemsRespData, FeedGroupItemsResp>()
        .await
    }

    /// Look up live and soft-deleted membership for the specified chat IDs.
    pub async fn batch_query_item(
        &self,
        feed_group_id: &str,
        chat_ids: &[ChatId],
        option: &RequestOption,
    ) -> Result<FeedGroupItemsResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("feed_group_id", feed_group_id)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v1/groups/:feed_group_id/batch_query_item",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("feed_group_id", feed_group_id)
        .json_body(&ItemsBody::chats(chat_ids)?)?
        .send_response::<FeedGroupItemsRespData, FeedGroupItemsResp>()
        .await
    }

    /// Add chats to a normal group. Check `failed_items` even on success.
    pub async fn batch_add_item(
        &self,
        feed_group_id: &str,
        chat_ids: &[ChatId],
        option: &RequestOption,
    ) -> Result<ChangeFeedGroupItemsResp, LarkError> {
        self.change_items(
            "/open-apis/im/v1/groups/:feed_group_id/batch_add_item",
            feed_group_id,
            chat_ids,
            option,
        )
        .await
    }

    /// Remove chats from a normal group. Check `failed_items` even on success.
    pub async fn batch_remove_item(
        &self,
        feed_group_id: &str,
        chat_ids: &[ChatId],
        option: &RequestOption,
    ) -> Result<ChangeFeedGroupItemsResp, LarkError> {
        self.change_items(
            "/open-apis/im/v1/groups/:feed_group_id/batch_remove_item",
            feed_group_id,
            chat_ids,
            option,
        )
        .await
    }

    async fn change_items(
        &self,
        path: &'static str,
        feed_group_id: &str,
        chat_ids: &[ChatId],
        option: &RequestOption,
    ) -> Result<ChangeFeedGroupItemsResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("feed_group_id", feed_group_id)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .path_param("feed_group_id", feed_group_id)
        .json_body(&ItemsBody::chats(chat_ids)?)?
        .without_replay()
        .send_response::<ChangeFeedGroupItemsRespData, ChangeFeedGroupItemsResp>()
        .await
    }
}
