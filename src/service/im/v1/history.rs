//! Reading a single message or one page of chat and thread history.

use std::fmt;

use super::{
    GetMessageResp, GetMessageRespData, ListMessageResp, ListMessageRespData, Message,
    MessageContentError, MessageResource, UserIdType,
};
use crate::constants::AccessTokenType;
use crate::id::{ChatId, MessageId, ThreadId};
use crate::service::common::{PageIteratorState, RestRequest};
use crate::service::search_cursor::{SearchCursor, continuation};
use crate::{LarkError, RequestOption};

/// Optional card format for single-message and history reads.
/// Omitting the option requests the platform's receive-event representation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageCardFormat {
    /// Original Card JSON 1.0 or 2.0 document sent by the author.
    Original,
    /// Platform-specific raw content used by the official CLI.
    Raw,
}

impl MessageCardFormat {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Original => "user_card_content",
            Self::Raw => "raw_card_content",
        }
    }
}

/// Options for reading a message and any enclosed forwarded messages.
#[derive(Debug, Clone, Copy)]
#[must_use]
pub struct GetMessageQuery<'a> {
    message_id: &'a MessageId,
    user_id_type: Option<UserIdType>,
    with_sender_name: Option<bool>,
    card_format: Option<MessageCardFormat>,
}

impl<'a> GetMessageQuery<'a> {
    /// Select one message. All display options are omitted initially.
    pub fn new(message_id: &'a MessageId) -> Self {
        Self {
            message_id,
            user_id_type: None,
            with_sender_name: None,
            card_format: None,
        }
    }

    /// Select the namespace for returned user IDs.
    pub fn user_id_type(mut self, value: impl Into<Option<UserIdType>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    /// Request or explicitly disable sender names.
    pub fn with_sender_name(mut self, enabled: bool) -> Self {
        self.with_sender_name = Some(enabled);
        self
    }

    /// Select an alternate card representation.
    pub fn card_format(mut self, format: MessageCardFormat) -> Self {
        self.card_format = Some(format);
        self
    }
}

/// A conversation or a topic. The choice determines both query parameters.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum MessageContainer<'a> {
    /// List a conversation's messages.
    Chat(&'a ChatId),
    /// List a topic's messages.
    Thread(&'a ThreadId),
}

/// History order by message creation time. Keep it unchanged between pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageOrder {
    /// Oldest first, the platform default.
    Ascending,
    /// Newest first.
    Descending,
}

impl MessageOrder {
    fn as_str(self) -> &'static str {
        match self {
            Self::Ascending => "ByCreateTimeAsc",
            Self::Descending => "ByCreateTimeDesc",
        }
    }
}

/// A closed interval of message creation times in milliseconds.
/// The list request covers whole seconds. Use [Self::contains] on each result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryWindow {
    start_ms: i64,
    end_ms: i64,
}

impl HistoryWindow {
    /// Include all messages between two Unix millisecond timestamps, inclusive.
    /// The request extends through the second containing the upper bound.
    pub fn from_milliseconds(start_ms: i64, end_ms: i64) -> Result<Self, LarkError> {
        if start_ms < 0 || end_ms < start_ms {
            return Err(LarkError::out_of_range(
                "history_window",
                "expected ordered, nonnegative millisecond timestamps",
            ));
        }
        Ok(Self { start_ms, end_ms })
    }

    /// Include the given milliseconds on either side of an anchor timestamp.
    pub fn around(anchor_ms: i64, before_ms: i64, after_ms: i64) -> Result<Self, LarkError> {
        if before_ms < 0 || after_ms < 0 {
            return Err(LarkError::out_of_range(
                "history_window",
                "expected nonnegative offsets",
            ));
        }
        let error = || LarkError::out_of_range("history_window", "timestamp overflow");
        let start = anchor_ms.checked_sub(before_ms).ok_or_else(error)?;
        let end = anchor_ms.checked_add(after_ms).ok_or_else(error)?;
        Self::from_milliseconds(start, end)
    }

    /// First second to request.
    pub fn start_seconds(&self) -> i64 {
        self.start_ms / 1000
    }

    /// Request up to the start of the second after the last matching millisecond.
    pub fn end_seconds(&self) -> i64 {
        // The division leaves room for one more second even at i64::MAX.
        self.end_ms / 1000 + 1
    }

    /// Whether a millisecond timestamp falls inside the original interval.
    pub fn contains(&self, timestamp_ms: i64) -> bool {
        (self.start_ms..=self.end_ms).contains(&timestamp_ms)
    }
}

impl Message {
    /// Parse the server's Unix millisecond timestamp without assuming that
    /// a missing time is zero. Invalid or overflowing timestamps are errors.
    pub fn create_time_ms(&self) -> Result<Option<i64>, LarkError> {
        self.create_time
            .as_deref()
            .map(|value| {
                value
                    .parse::<i64>()
                    .ok()
                    .filter(|ms| *ms >= 0)
                    .ok_or_else(|| LarkError::from(MessageContentError::Invalid("create_time")))
            })
            .transpose()
    }
}

/// A single chat or thread history query. All optional parameters are omitted by default.
#[derive(Clone, Copy)]
#[must_use]
pub struct ListMessageQuery<'a> {
    container: MessageContainer<'a>,
    start_time: Option<i64>,
    end_time: Option<i64>,
    order: Option<MessageOrder>,
    page_size: Option<i64>,
    page_token: Option<&'a str>,
    with_sender_name: Option<bool>,
    card_format: Option<MessageCardFormat>,
    only_thread_root_messages: Option<bool>,
}

impl fmt::Debug for ListMessageQuery<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListMessageQuery").finish_non_exhaustive()
    }
}

impl<'a> ListMessageQuery<'a> {
    /// Read a conversation. A normal group returns only the root for a topic.
    pub fn chat(chat_id: &'a ChatId) -> Self {
        Self::new(MessageContainer::Chat(chat_id))
    }

    /// Read the messages of a particular topic. Time filters are unsupported.
    pub fn thread(thread_id: &'a ThreadId) -> Self {
        Self::new(MessageContainer::Thread(thread_id))
    }

    /// Select the container without additional filters.
    pub fn new(container: MessageContainer<'a>) -> Self {
        Self {
            container,
            start_time: None,
            end_time: None,
            order: None,
            page_size: None,
            page_token: None,
            with_sender_name: None,
            card_format: None,
            only_thread_root_messages: None,
        }
    }

    /// Request the whole seconds covering a millisecond chat history window.
    pub fn window(self, window: HistoryWindow) -> Self {
        self.start_time_seconds(window.start_seconds())
            .end_time_seconds(window.end_seconds())
    }

    /// Set the chat history start as a Unix timestamp in seconds.
    pub fn start_time_seconds(mut self, value: impl Into<Option<i64>>) -> Self {
        self.start_time = value.into();
        self
    }

    /// Set the chat history end as a Unix timestamp in seconds.
    pub fn end_time_seconds(mut self, value: impl Into<Option<i64>>) -> Self {
        self.end_time = value.into();
        self
    }

    /// Select creation-time order for the entire traversal.
    pub fn order(mut self, value: MessageOrder) -> Self {
        self.order = Some(value);
        self
    }

    /// Set the requested number of messages per page, from 1 to 50. Default 20.
    pub fn page_size(mut self, value: i64) -> Self {
        self.page_size = Some(value);
        self
    }

    /// Resume from an opaque nonempty cursor.
    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page_token = value.into();
        self
    }

    /// Request or explicitly disable sender names.
    pub fn with_sender_name(mut self, enabled: bool) -> Self {
        self.with_sender_name = Some(enabled);
        self
    }

    /// Select an alternate card representation.
    pub fn card_format(mut self, format: MessageCardFormat) -> Self {
        self.card_format = Some(format);
        self
    }

    /// Ask for topic roots only when reading a topic group by chat ID.
    pub fn only_thread_root_messages(mut self, enabled: bool) -> Self {
        self.only_thread_root_messages = Some(enabled);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if matches!(self.container, MessageContainer::Thread(_))
            && (self.start_time.is_some()
                || self.end_time.is_some()
                || self.only_thread_root_messages.is_some())
        {
            return Err(LarkError::conflict(
                "container_id_type",
                "time and topic-root filters require a chat",
            ));
        }
        if self.start_time.is_some_and(|t| t < 0)
            || self.end_time.is_some_and(|t| t < 0)
            || matches!((self.start_time, self.end_time), (Some(start), Some(end)) if start > end)
        {
            return Err(LarkError::out_of_range(
                "time_range",
                "expected ordered, nonnegative Unix seconds",
            ));
        }
        if self.page_size.is_some_and(|size| !(1..=50).contains(&size)) {
            return Err(LarkError::out_of_range(
                "page_size",
                "expected 1 to 50 messages per page",
            ));
        }
        if self.page_token.is_some_and(str::is_empty) {
            return Err(LarkError::missing_parameter("page_token"));
        }
        Ok(())
    }
}

impl<'a> MessageResource<'a> {
    /// Read a message with a user or tenant token and message read access.
    /// A merged forward can contain additional items. This performs one logical read.
    pub async fn get(
        &self,
        message_id: &MessageId,
        user_id_type: Option<UserIdType>,
        option: &RequestOption,
    ) -> Result<GetMessageResp, LarkError> {
        let query = GetMessageQuery::new(message_id).user_id_type(user_id_type);
        self.get_by_query(&query, option).await
    }

    /// Read a message, preserving all returned items and the requested card format.
    /// Requires a user or tenant token and message read access. Normal read retries apply.
    pub async fn get_by_query(
        &self,
        query: &GetMessageQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetMessageResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/messages/:message_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("message_id", query.message_id.as_str())
        .query("user_id_type", query.user_id_type.map(UserIdType::as_str))
        .query("with_sender_name", query.with_sender_name)
        .query(
            "card_msg_content_type",
            query.card_format.map(MessageCardFormat::as_str),
        )
        .send_response::<GetMessageRespData, GetMessageResp>()
        .await
    }

    /// Read a page with the platform's default display and paging options.
    /// Use [Self::list_by_query] to supply filters and a starting cursor.
    pub async fn list(
        &self,
        container: MessageContainer<'_>,
        option: &RequestOption,
    ) -> Result<ListMessageResp, LarkError> {
        self.list_by_query(&ListMessageQuery::new(container), option)
            .await
    }

    /// Read one chat or thread history page with a user or tenant token.
    /// Requires message read access such as `im:message:readonly`. Normal retries apply.
    pub async fn list_by_query(
        &self,
        query: &ListMessageQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListMessageResp, LarkError> {
        query.validate()?;
        let (kind, id) = match query.container {
            MessageContainer::Chat(id) => ("chat", id.as_str()),
            MessageContainer::Thread(id) => ("thread", id.as_str()),
        };
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/im/v1/messages",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("container_id_type", kind)
        .query("container_id", id)
        .query("start_time", query.start_time)
        .query("end_time", query.end_time)
        .query("sort_type", query.order.map(MessageOrder::as_str))
        .query("page_size", query.page_size)
        .query("page_token", query.page_token)
        .query("with_sender_name", query.with_sender_name)
        .query("only_thread_root_messages", query.only_thread_root_messages)
        .query(
            "card_msg_content_type",
            query.card_format.map(MessageCardFormat::as_str),
        )
        .send_response::<ListMessageRespData, ListMessageResp>()
        .await
    }

    /// Prepare a traversal with one logical read per page. The traversal
    /// borrows the same request options for every page and retry.
    pub fn list_pages<'b>(
        &self,
        query: ListMessageQuery<'b>,
        option: &'b RequestOption,
    ) -> MessageHistoryPages<'b>
    where
        'a: 'b,
    {
        MessageHistoryPages {
            resource: self.clone(),
            query,
            option,
            cursor: SearchCursor::new(query.page_token),
        }
    }

    /// Iterate by item, stopping at the first empty page. Set a resume cursor
    /// on [ListMessageQuery::page_token] before constructing a new iterator.
    /// Use [Self::list_pages] to inspect empty pages and decide whether to
    /// follow their continuations.
    ///
    /// Buffered items and later requests share the same request options.
    /// Start a new traversal to replace an explicit access token.
    ///
    /// ```compile_fail,E0506
    /// use larksuite_oapi_sdk_rs::service::im::ListMessageQuery;
    /// use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
    ///
    /// async fn read(client: &LarkClient, query: ListMessageQuery<'_>, mut option: RequestOption)
    ///     -> Result<(), LarkError>
    /// {
    ///     let mut messages = client.im().message.list_by_iterator(query, &option);
    ///     let _ = messages.next().await?;
    ///     option.user_access_token = Some("another-user".into());
    ///     let _ = messages.next().await?;
    ///     Ok(())
    /// }
    /// ```
    pub fn list_by_iterator<'b>(
        &self,
        query: ListMessageQuery<'b>,
        option: &'b RequestOption,
    ) -> ListMessageIterator<'b>
    where
        'a: 'b,
    {
        ListMessageIterator {
            pages: self.list_pages(query, option),
            state: PageIteratorState::default(),
        }
    }
}

/// A lazy traversal preserving the query's filters and opaque starting cursor.
#[must_use]
#[derive(Clone)]
pub struct MessageHistoryPages<'a> {
    resource: MessageResource<'a>,
    query: ListMessageQuery<'a>,
    option: &'a RequestOption,
    cursor: SearchCursor,
}

impl MessageHistoryPages<'_> {
    /// The next request cursor, including a supplied starting cursor.
    pub fn next_page_token(&self) -> Option<&str> {
        self.cursor.token()
    }

    /// Read one page. An empty page may have a continuation. A missing or
    /// repeated cursor when more pages are expected ends the traversal before
    /// returning that page. Items may recur across valid pages. Failed reads
    /// can be retried with the same cursor and request options.
    pub async fn next(&mut self) -> Result<Option<ListMessageResp>, LarkError> {
        if self.cursor.done() {
            return Ok(None);
        }
        let query = self.query.page_token(self.cursor.token());
        let response = self.resource.list_by_query(&query, self.option).await?;
        let data = response
            .data
            .as_ref()
            .ok_or_else(|| response.api_resp.missing_field("data"))?;
        let token = continuation(data.has_more, data.page_token.as_deref(), None);
        self.cursor.advance(data.has_more == Some(true), token)?;
        Ok(Some(response))
    }
}

/// A lazy, item-oriented iterator retaining the query on every request.
#[must_use]
#[derive(Clone)]
pub struct ListMessageIterator<'a> {
    pages: MessageHistoryPages<'a>,
    state: PageIteratorState<Message>,
}

impl fmt::Debug for ListMessageIterator<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListMessageIterator")
            .finish_non_exhaustive()
    }
}

impl ListMessageIterator<'_> {
    /// Limit emitted items. Zero keeps the default of no item limit.
    pub fn limit(mut self, limit: usize) -> Self {
        self.state = self.state.limit(limit);
        self
    }

    /// Cursor supplied by the last nonempty page. A limit may leave items buffered.
    pub fn next_page_token(&self) -> Option<&str> {
        self.state.next_page_token()
    }

    /// Yield a buffered message or fetch one more page with the same identity.
    pub async fn next(&mut self) -> Result<Option<Message>, LarkError> {
        if let Some(item) = self.state.pop() {
            return Ok(Some(item));
        }
        if !self.state.should_fetch() {
            return Ok(None);
        }
        let Some(response) = self.pages.next().await? else {
            return Ok(None);
        };
        let data = response.into_data()?;
        self.state
            .accept_page(data.items, data.page_token, data.has_more)?;
        Ok(self.state.pop())
    }
}
