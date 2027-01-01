#[cfg(feature = "channel")]
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[cfg(feature = "channel")]
use crate::LarkError;
#[cfg(feature = "channel")]
use crate::event::CardActionTriggerRequest;
#[cfg(feature = "channel")]
use crate::events::im::P2MessageReceiveV1;
use crate::id::UserIdentity;
#[cfg(feature = "channel")]
use crate::id::{AppId, ChatId, MessageId, PersonId, ReceivedId, ThreadId};
#[cfg(feature = "channel")]
use crate::service::im::{DecodeOptions, DecodedContent, MessageField, SyncToChatInfo};

#[cfg(feature = "channel")]
use super::identity::BotIdentity;

#[cfg(feature = "channel")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelSender {
    pub sender_type: String,
    pub tenant_key: String,
    pub user_id: Option<UserIdentity>,
    /// Whether this sender is an agent employee, when reported.
    pub is_agent: Option<bool>,
}

#[cfg(feature = "channel")]
impl ChannelSender {
    pub(super) fn matches_any(&self, ids: &HashSet<PersonId>) -> bool {
        self.user_id
            .as_ref()
            .is_some_and(|user| ids.iter().any(|id| id.matches(user)))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ChannelMention {
    pub key: String,
    pub id: Option<UserIdentity>,
    pub mentioned_type: String,
    pub name: String,
    pub tenant_key: String,
    pub is_bot: bool,
    /// Whether the mentioned user is an agent employee, when reported.
    pub is_agent: Option<bool>,
}

#[cfg(feature = "channel")]
impl ChannelMention {
    pub(super) fn is_mention_all(&self) -> bool {
        let mentioned_type = self.mentioned_type.to_ascii_lowercase();
        let key = self.key.to_ascii_lowercase();
        matches!(
            mentioned_type.as_str(),
            "all" | "mention_all" | "at_all" | "user_all"
        ) || matches!(key.as_str(), "all" | "@all" | "@_all")
    }

    pub(super) fn matches_identity(&self, identity: &BotIdentity) -> bool {
        let Some(id) = &self.id else {
            return false;
        };
        identity
            .open_id
            .as_ref()
            .is_some_and(|bot| id.open_id() == Some(bot))
            || identity
                .user_id
                .as_ref()
                .is_some_and(|bot| id.user_id() == Some(bot))
            || identity
                .union_id
                .as_ref()
                .is_some_and(|bot| id.union_id() == Some(bot))
    }
}

#[cfg(feature = "channel")]
#[derive(Clone, Serialize, Deserialize)]
pub struct NormalizedMessage {
    pub message_id: MessageId,
    pub root_id: Option<MessageId>,
    pub parent_id: Option<MessageId>,
    pub thread_id: Option<ThreadId>,
    pub chat_id: Option<ChatId>,
    /// The enclosing message in a merged forward.
    pub upper_message_id: Option<MessageId>,
    /// Synchronization details supplied by the platform.
    pub sync_to_chat_info: Option<SyncToChatInfo>,
    pub chat_type: String,
    pub message_type: String,
    /// Original encoded body, including invalid fields. Use [Self::decode_content] to read it.
    pub content: MessageField,
    pub create_time: String,
    pub update_time: String,
    pub sender: ChannelSender,
    pub mentions: Vec<ChannelMention>,
    pub mention_all: bool,
    pub mentioned_bot: bool,
}

#[cfg(feature = "channel")]
redacted_debug!(NormalizedMessage);

#[cfg(feature = "channel")]
impl NormalizedMessage {
    /// Normalize a message after checking its IDs and supplied relationships.
    pub fn from_event(event: P2MessageReceiveV1) -> Result<Self, LarkError> {
        let ids = event.message.identifiers()?;
        let message_id = ids.message_id().clone();
        let root_id = ids.root_id().cloned();
        let parent_id = ids.parent_id().cloned();
        let thread_id = ids.thread_id().cloned();
        let chat_id = ids.chat_id().cloned();
        let upper_message_id = ids.upper_message_id().cloned();
        let mentions: Vec<_> = event
            .message
            .mentions
            .into_iter()
            .map(|mention| ChannelMention {
                key: mention.key,
                id: mention.id,
                mentioned_type: mention.mentioned_type,
                name: mention.name,
                tenant_key: mention.tenant_key,
                is_bot: false,
                is_agent: mention.is_agent,
            })
            .collect();
        let mention_all = mentions.iter().any(ChannelMention::is_mention_all);
        Ok(Self {
            message_id,
            root_id,
            parent_id,
            thread_id,
            chat_id,
            upper_message_id,
            sync_to_chat_info: event.message.sync_to_chat_info,
            chat_type: event.message.chat_type,
            message_type: event.message.message_type,
            content: event.message.content,
            create_time: event.message.create_time,
            update_time: event.message.update_time,
            sender: ChannelSender {
                sender_type: event.sender.sender_type,
                tenant_key: event.sender.tenant_key,
                user_id: event.sender.sender_id,
                is_agent: event.sender.is_agent,
            },
            mentions,
            mention_all,
            mentioned_bot: false,
        })
    }

    /// Decode the original body with the same options as IM history and events.
    /// A failed conversion leaves the raw message available.
    pub fn decode_content(&self, options: &DecodeOptions) -> Result<DecodedContent<'_>, LarkError> {
        let mentions = self
            .mentions
            .iter()
            .map(|entry| (entry.key.as_str(), entry.name.as_str()));
        DecodedContent::from_event_fields(&self.message_type, &self.content, options, mentions)
    }

    pub(super) fn apply_bot_identity(&mut self, identity: Option<&BotIdentity>) {
        let Some(identity) = identity else {
            return;
        };
        for mention in &mut self.mentions {
            if mention.matches_identity(identity) {
                mention.is_bot = true;
                self.mentioned_bot = true;
            }
        }
    }
}

#[cfg(feature = "channel")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReactionAction {
    Created,
    Deleted,
}

#[cfg(feature = "channel")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedReaction {
    pub action: ReactionAction,
    pub message_id: ReceivedId<MessageId>,
    pub emoji_type: Option<String>,
    pub operator_type: String,
    pub user_id: Option<UserIdentity>,
    pub app_id: ReceivedId<AppId>,
    pub action_time: String,
}

#[cfg(feature = "channel")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BotMembershipAction {
    Added,
    Deleted,
}

#[cfg(feature = "channel")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotMembership {
    pub action: BotMembershipAction,
    pub chat_id: ReceivedId<ChatId>,
    pub operator_id: Option<UserIdentity>,
    pub external: bool,
    pub operator_tenant_key: String,
    pub name: String,
}

/// A channel receives the complete modern callback payload without projecting its fields.
#[cfg(feature = "channel")]
pub type NormalizedCardAction = CardActionTriggerRequest;

#[cfg(feature = "channel")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RejectReason {
    /// The event did not contain usable message identifiers.
    InvalidIdentifier,
    Duplicate,
    Stale,
    BotSender,
    MessageType,
    GroupNotAllowed,
    NoMention,
    MentionAll,
    DmDisabled,
    SenderNotAllowed,
}

#[cfg(feature = "channel")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectEvent {
    pub reason: RejectReason,
    pub event_key: Option<MessageId>,
    pub detail: String,
}

#[cfg(feature = "channel")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ChannelEvent {
    Message(Box<NormalizedMessage>),
    Reaction(Box<NormalizedReaction>),
    BotMembership(Box<BotMembership>),
    CardAction(Box<NormalizedCardAction>),
    Rejected(RejectEvent),
}

#[cfg(feature = "channel")]
#[derive(Debug, Clone)]
pub enum ChannelDecision<T> {
    Accepted(T),
    Rejected(RejectEvent),
}
