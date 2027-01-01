//! Task v2 searches and user-scoped related tasks.

use serde::{Deserialize, Serialize};

use super::{TaskV2ListData, TaskV2Resource, TasklistV2Resource};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    PageQuery, RestRequest, validate_user_json, validate_user_or_tenant_json,
};
use crate::service::search_cursor::{SearchCursor, continuation};
use crate::service::search_filter::{TimeRange, validate_page};

/// Search tasks by keyword or a combination of filters.
#[derive(Clone, Copy, Default, Serialize)]
#[must_use]
pub struct SearchTaskV2Query<'a> {
    query: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<TaskFilter<'a>>,
    #[serde(skip)]
    page: PageQuery<'a>,
    #[serde(skip)]
    user_id_type: Option<&'a str>,
}

#[derive(Clone, Copy, Default, Serialize)]
struct TaskFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    creator_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    assignee_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    follower_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_completed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    due_time: Option<TimeRange<'a>>,
}

impl<'a> SearchTaskV2Query<'a> {
    /// Supply a keyword or at least one filter before searching.
    pub fn new() -> Self {
        Self::default()
    }

    /// Match this keyword. Filter-only requests send an empty string.
    pub fn query(mut self, value: &'a str) -> Self {
        self.query = value;
        self
    }

    /// Filter by task creators.
    pub fn creator_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().creator_ids = Some(ids);
        self
    }

    /// Filter by assignees.
    pub fn assignee_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().assignee_ids = Some(ids);
        self
    }

    /// Filter by followers.
    pub fn follower_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().follower_ids = Some(ids);
        self
    }

    /// Match completed or incomplete tasks. Omit to include both.
    pub fn completed(mut self, value: bool) -> Self {
        self.filter.get_or_insert_default().is_completed = Some(value);
        self
    }

    /// Lower due time bound in RFC 3339 with an explicit offset or Z.
    pub fn due_start(mut self, value: &'a str) -> Self {
        self.filter
            .get_or_insert_default()
            .due_time
            .get_or_insert_default()
            .start_time = Some(value);
        self
    }

    /// Upper due time bound in RFC 3339, strictly after any lower bound.
    pub fn due_end(mut self, value: &'a str) -> Self {
        self.filter
            .get_or_insert_default()
            .due_time
            .get_or_insert_default()
            .end_time = Some(value);
        self
    }

    /// Set the ID type for people filters.
    pub fn user_id_type(mut self, value: &'a str) -> Self {
        self.user_id_type = Some(value);
        self
    }

    /// Set the page size (1–30, default 15) and optional continuation.
    pub fn page(mut self, value: PageQuery<'a>) -> Self {
        self.page = value;
        self
    }
}

/// Search task lists by keyword, creator or creation time.
#[derive(Clone, Copy, Default, Serialize)]
#[must_use]
pub struct SearchTasklistV2Query<'a> {
    query: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    filter: Option<TasklistFilter<'a>>,
    #[serde(skip)]
    page: PageQuery<'a>,
    #[serde(skip)]
    user_id_type: Option<&'a str>,
}

#[derive(Clone, Copy, Default, Serialize)]
struct TasklistFilter<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    user_id: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    create_time: Option<TimeRange<'a>>,
}

impl<'a> SearchTasklistV2Query<'a> {
    /// Supply a keyword or at least one filter before searching.
    pub fn new() -> Self {
        Self::default()
    }

    /// Match up to 50 Unicode characters. Filter-only requests send an empty string.
    pub fn query(mut self, value: &'a str) -> Self {
        self.query = value;
        self
    }

    /// The task list endpoint expects creator IDs in the array named `user_id`.
    pub fn creator_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.filter.get_or_insert_default().user_id = Some(ids);
        self
    }

    /// Lower creation time bound in RFC 3339 with an explicit offset or Z.
    pub fn created_after(mut self, value: &'a str) -> Self {
        self.filter
            .get_or_insert_default()
            .create_time
            .get_or_insert_default()
            .start_time = Some(value);
        self
    }

    /// Upper creation time bound in RFC 3339, strictly after any lower bound.
    pub fn created_before(mut self, value: &'a str) -> Self {
        self.filter
            .get_or_insert_default()
            .create_time
            .get_or_insert_default()
            .end_time = Some(value);
        self
    }

    /// Set the ID type for the creator filter.
    pub fn user_id_type(mut self, value: &'a str) -> Self {
        self.user_id_type = Some(value);
        self
    }

    /// Set the page size (1–30, default 15) and optional continuation.
    pub fn page(mut self, value: PageQuery<'a>) -> Self {
        self.page = value;
        self
    }
}

/// List tasks related to the current user in ascending update order.
#[derive(Clone, Copy, Default)]
#[must_use]
pub struct ListRelatedTaskV2Query<'a> {
    page: PageQuery<'a>,
    user_id_type: Option<&'a str>,
    completed: Option<bool>,
    task_updated_time: Option<&'a str>,
}

impl<'a> ListRelatedTaskV2Query<'a> {
    /// Include all related tasks unless a filter is supplied.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the page size and optional continuation.
    pub fn page(mut self, value: PageQuery<'a>) -> Self {
        self.page = value;
        self
    }

    /// Set the user ID type for returned tasks.
    pub fn user_id_type(mut self, value: &'a str) -> Self {
        self.user_id_type = Some(value);
        self
    }

    /// Select only completed or incomplete tasks. Omit to include both.
    pub fn completed(mut self, value: bool) -> Self {
        self.completed = Some(value);
        self
    }

    /// Filter by last update time in Unix milliseconds, sent as a decimal string.
    pub fn task_updated_time(mut self, value: &'a str) -> Self {
        self.task_updated_time = Some(value);
        self
    }
}

/// Metadata attached to a task or task list search hit.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct TaskSearchMeta {
    /// Link to the matching task or list.
    pub app_link: Option<String>,
    /// Avatar URL.
    pub avatar: Option<String>,
    /// Description returned by search.
    pub description: Option<String>,
}

/// A search hit, without an additional detail request.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct TaskSearchItem {
    /// ID of the task or task list.
    pub id: Option<String>,
    /// Display snippet, including any highlight tags.
    pub display_info: Option<String>,
    /// Metadata supplied by search.
    pub meta_data: Option<TaskSearchMeta>,
}

/// One page of task or task list search matches.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct TaskSearchData {
    /// Matches in server order. An empty page can have a continuation.
    pub items: Option<Vec<TaskSearchItem>>,
    /// Total matches reported by the service.
    pub total: Option<i64>,
    /// Whether more results are available.
    pub has_more: Option<bool>,
    /// Opaque continuation returned by the server.
    pub page_token: Option<String>,
    /// Information about query truncation or incomplete results on this page.
    pub notice: Option<String>,
}

impl TaskSearchData {
    /// Return the nonempty continuation only when the server reports more results.
    pub fn next_page_token(&self) -> Option<&str> {
        continuation(self.has_more, self.page_token.as_deref(), None)
    }
}

impl_resp_v2!(SearchTaskV2Resp, TaskSearchData, redacted);
impl_resp_v2!(SearchTasklistV2Resp, TaskSearchData, redacted);
impl_resp_v2!(ListRelatedTaskV2Resp, TaskV2ListData, redacted);

fn validate_ids(ids: &[&str]) -> Result<(), LarkError> {
    if ids.is_empty()
        || ids
            .iter()
            .any(|id| id.is_empty() || id.contains(char::is_whitespace))
    {
        return Err(LarkError::missing("user_ids", "expected nonblank user IDs"));
    }
    Ok(())
}

fn validate_search(keyword: &str, filtered: bool, page: PageQuery<'_>) -> Result<(), LarkError> {
    if keyword.trim().is_empty() && !filtered {
        return Err(LarkError::missing(
            "keyword",
            "expected a keyword or filter",
        ));
    }
    validate_page(page)
}

fn validate_id_type(value: Option<&str>) -> Result<(), LarkError> {
    if value.is_some_and(|id| id.trim().is_empty()) {
        return Err(LarkError::missing("user_id_type", "blank user_id_type"));
    }
    Ok(())
}

impl TaskV2Resource<'_> {
    /// Search with a user or tenant token and `task:task:read`. Normal request retries
    /// apply. Each call reads one page without fetching individual tasks.
    pub async fn search(
        &self,
        query: &SearchTaskV2Query<'_>,
        option: &RequestOption,
    ) -> Result<SearchTaskV2Resp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_id_type(query.user_id_type)?;
        validate_search(query.query, query.filter.is_some(), query.page)?;
        if let Some(filter) = query.filter {
            for ids in [filter.creator_ids, filter.assignee_ids, filter.follower_ids]
                .into_iter()
                .flatten()
            {
                validate_ids(ids)?;
            }
            if let Some(range) = filter.due_time {
                range.validate_strict("due time")?;
            }
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/task/v2/tasks/search",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .page_query(query.page)
        .query("user_id_type", query.user_id_type)
        .json_body(query)?
        .send_v2_response::<TaskSearchData, SearchTaskV2Resp>()
        .await
    }

    /// Read one page of tasks the user owns, follows, created or assigned.
    /// Requires a user token and `task:task:read`. Normal GET retries apply.
    pub async fn list_related(
        &self,
        query: &ListRelatedTaskV2Query<'_>,
        option: &RequestOption,
    ) -> Result<ListRelatedTaskV2Resp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_id_type(query.user_id_type)?;
        if query.page.page_size.is_some_and(|n| n <= 0)
            || query.page.page_token.is_some_and(str::is_empty)
        {
            return Err(LarkError::invalid(
                "pagination",
                "invalid related task pagination",
            ));
        }
        if query
            .task_updated_time
            .is_some_and(|t| t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(LarkError::invalid(
                "task_updated_time",
                "expected a decimal task_updated_time",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/task/v2/task_v2/list_related_task",
            vec![AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .query("user_id_type", query.user_id_type)
        .query("completed", query.completed)
        .query("task_updated_time", query.task_updated_time)
        .send_v2_response::<TaskV2ListData, ListRelatedTaskV2Resp>()
        .await
    }
}

impl TasklistV2Resource<'_> {
    /// Search with a user or tenant token and `task:tasklist:read`. Normal request retries
    /// apply. Each call reads one page without fetching individual lists.
    pub async fn search(
        &self,
        query: &SearchTasklistV2Query<'_>,
        option: &RequestOption,
    ) -> Result<SearchTasklistV2Resp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_id_type(query.user_id_type)?;
        validate_search(query.query, query.filter.is_some(), query.page)?;
        if query.query.chars().count() > 50 {
            return Err(LarkError::out_of_range(
                "keyword",
                "task list keyword exceeds 50 characters",
            ));
        }
        if let Some(filter) = query.filter {
            if let Some(ids) = filter.user_id {
                validate_ids(ids)?;
            }
            if let Some(range) = filter.create_time {
                range.validate_strict("creation time")?;
            }
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/task/v2/tasklists/search",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .page_query(query.page)
        .query("user_id_type", query.user_id_type)
        .json_body(query)?
        .send_v2_response::<TaskSearchData, SearchTasklistV2Resp>()
        .await
    }
}

macro_rules! task_pages {
    ($pages:ident, $resource:ident, $start:ident, $read:ident, $query:ident, $response:ident) => {
        impl<'a> $resource<'a> {
            /// Start a lazy traversal with the same filters, identity and optional initial cursor.
            pub fn $start<'b>(&self, query: $query<'b>, option: &'b RequestOption) -> $pages<'b>
            where
                'a: 'b,
            {
                $pages {
                    resource: $resource {
                        config: self.config,
                    },
                    query,
                    option,
                    cursor: SearchCursor::new(query.page.page_token),
                }
            }
        }

        /// A resumable traversal of Task v2 pages in server order.
        #[must_use]
        pub struct $pages<'a> {
            resource: $resource<'a>,
            query: $query<'a>,
            option: &'a RequestOption,
            cursor: SearchCursor,
        }

        impl $pages<'_> {
            /// Cursor for the next request, including after a failed fetch.
            pub fn next_page_token(&self) -> Option<&str> {
                self.cursor.token()
            }

            /// Fetch one page, even if empty. A missing or repeated continuation
            /// stops traversal with an error. Failed fetches keep their cursor.
            pub async fn next(&mut self) -> Result<Option<$response>, LarkError> {
                if self.cursor.done() {
                    return Ok(None);
                }
                let mut query = self.query;
                query.page.page_token = self.cursor.token();
                let response = self.resource.$read(&query, self.option).await?;
                let data = response.data.as_ref();
                let has_more = data.is_some_and(|page| page.has_more == Some(true));
                let next = data
                    .and_then(|page| page.page_token.as_deref())
                    .filter(|t| !t.is_empty());
                self.cursor.advance(has_more, next)?;
                Ok(Some(response))
            }
        }
    };
}

task_pages!(
    TaskSearchPages,
    TaskV2Resource,
    search_pages,
    search,
    SearchTaskV2Query,
    SearchTaskV2Resp
);
task_pages!(
    TasklistSearchPages,
    TasklistV2Resource,
    search_pages,
    search,
    SearchTasklistV2Query,
    SearchTasklistV2Resp
);
task_pages!(
    RelatedTaskPages,
    TaskV2Resource,
    list_related_pages,
    list_related,
    ListRelatedTaskV2Query,
    ListRelatedTaskV2Resp
);
