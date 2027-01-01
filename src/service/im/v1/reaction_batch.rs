use serde::{Deserialize, Deserializer, Serialize};

use super::batch::valid_id;
use super::{MessageReactionResource, Operator, UserIdType};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::id::{MessageId, ReactionId, ReceivedId};
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_or_tenant_json};

const MAX_QUERIES: usize = 20;

/// One message and its independent reaction cursor.
#[derive(Clone, Copy, Serialize)]
#[must_use]
pub struct MessageReactionQuery<'a> {
    message_id: &'a MessageId,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_token: Option<&'a str>,
}

impl<'a> MessageReactionQuery<'a> {
    /// Start at the first page of reactions for an `om_` message ID.
    pub fn new(message_id: &'a MessageId) -> Self {
        Self {
            message_id,
            page_token: None,
        }
    }

    /// Resume with the token returned for this particular message.
    pub fn page_token(mut self, token: &'a str) -> Self {
        self.page_token = Some(token);
        self
    }
}

/// Parameters for [MessageReactionResource::batch_query].
#[derive(Clone, Serialize)]
#[must_use]
pub struct BatchMessageReactionsQuery<'a> {
    queries: Vec<MessageReactionQuery<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    page_size_per_message: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reaction_type: Option<&'a str>,
    #[serde(skip)]
    user_id_type: Option<UserIdType>,
}

impl<'a> BatchMessageReactionsQuery<'a> {
    /// Accept 1–20 message queries, counting duplicates.
    pub fn new(
        queries: impl IntoIterator<Item = MessageReactionQuery<'a>>,
    ) -> Result<Self, LarkError> {
        let queries: Vec<_> = queries.into_iter().take(MAX_QUERIES + 1).collect();
        if !(1..=MAX_QUERIES).contains(&queries.len()) {
            return Err(LarkError::out_of_range(
                "queries",
                format!("expected 1–{MAX_QUERIES} message queries"),
            ));
        }
        if queries.iter().any(|query| {
            !valid_id(query.message_id.as_str(), "om_")
                || query.page_token.is_some_and(str::is_empty)
        }) {
            return Err(LarkError::invalid(
                "message_id",
                "expected an om_ message ID and a nonempty cursor if supplied",
            ));
        }
        Ok(Self {
            queries,
            page_size_per_message: None,
            reaction_type: None,
            user_id_type: None,
        })
    }

    /// Request a positive number of reactions per message. The server default is 10.
    pub fn page_size_per_message(mut self, size: i32) -> Self {
        self.page_size_per_message = Some(size);
        self
    }

    /// Restrict the read to an emoji type such as `SMILE`. Omit to read all types.
    pub fn reaction_type(mut self, value: &'a str) -> Self {
        self.reaction_type = Some(value);
        self
    }

    /// Select the user ID format for reaction operators.
    pub fn user_id_type(mut self, value: UserIdType) -> Self {
        self.user_id_type = Some(value);
        self
    }
}

/// Results for a single batch. Match each collection by message ID.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BatchQueryMessageReactionRespData {
    /// Per-message pages of individual reactions.
    pub success_msg_reaction_details: Option<Vec<MessageReactionDetails>>,
    /// Counts across all reactions on each message.
    pub success_msg_reaction_counts: Option<Vec<MessageReactionCounts>>,
    /// Messages that could not be read, even when the overall request succeeded.
    pub fail_msg_reaction_details: Option<Vec<MessageReactionFailure>>,
}

/// A page of reactions for one successfully read message.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MessageReactionDetails {
    /// ID of the message.
    #[serde(default)]
    pub message_id: ReceivedId<MessageId>,
    /// Whether this message has another page.
    pub has_more: Option<bool>,
    /// Opaque continuation for this message alone.
    pub page_token: Option<String>,
    /// Reactions on this page.
    pub message_reaction_items: Option<Vec<BatchMessageReaction>>,
}

/// A batch reaction uses a flat `emoji_type` field.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct BatchMessageReaction {
    /// Unique reaction ID.
    #[serde(default)]
    pub reaction_id: ReceivedId<ReactionId>,
    /// Actor who added the reaction.
    pub operator: Option<Operator>,
    /// Time the reaction was added, as returned by the service.
    pub action_time: Option<String>,
    /// Emoji name.
    pub emoji_type: Option<String>,
}

/// Reaction totals for one message.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MessageReactionCounts {
    /// ID of the message.
    #[serde(default)]
    pub message_id: ReceivedId<MessageId>,
    /// Counts by emoji.
    pub reaction_count: Option<Vec<ReactionCount>>,
}

/// One emoji's total on a message.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct ReactionCount {
    /// Emoji name.
    pub reaction_type: Option<String>,
    /// Count decoded from a decimal string (Go SDK) or integer (CLI).
    #[serde(default, deserialize_with = "deserialize_count")]
    pub count: Option<u64>,
}

fn deserialize_count<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Count {
        Number(u64),
        Text(String),
    }
    match Option::<Count>::deserialize(deserializer)? {
        Some(Count::Number(n)) => Ok(Some(n)),
        Some(Count::Text(s)) => s.parse().map(Some).map_err(serde::de::Error::custom),
        None => Ok(None),
    }
}

/// A failed lookup is distinct from a message with zero reactions.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MessageReactionFailure {
    /// ID of the message.
    #[serde(default)]
    pub message_id: ReceivedId<MessageId>,
    /// Server-provided explanation of the failure.
    pub fail_reason: Option<String>,
}

impl_resp!(
    BatchQueryMessageReactionResp,
    BatchQueryMessageReactionRespData,
    redacted
);

impl MessageReactionResource<'_> {
    /// Read one batch with a user or tenant token and `im:message.reactions:read`.
    /// Uses normal retries. Inspect individual failures and explicitly request
    /// additional pages for messages that have more reactions.
    pub async fn batch_query(
        &self,
        query: &BatchMessageReactionsQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchQueryMessageReactionResp, LarkError> {
        if query.page_size_per_message.is_some_and(|size| size <= 0)
            || query.reaction_type.is_some_and(|s| s.trim().is_empty())
        {
            return Err(LarkError::invalid(
                "page_size_per_message",
                "expected positive page_size_per_message and a nonblank reaction type",
            ));
        }
        validate_user_or_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/im/v1/messages/reactions/batch_query",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", query.user_id_type.map(UserIdType::as_str))
        .json_body(query)?
        .send_response::<BatchQueryMessageReactionRespData, BatchQueryMessageReactionResp>()
        .await
    }
}
