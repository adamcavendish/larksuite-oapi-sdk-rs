use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::LarkError;
use crate::event::CardActionTriggerRequest;
use crate::events::im::{I18nNames, P2MessageReceiveV1};
use crate::id::{AppId, ChatId, MessageId, PersonId, ReceivedId, ThreadId, UserIdentity};
use crate::service::im::v1::MessageType;
use crate::service::im::{DecodeOptions, DecodedContent, MessageField, SyncToChatInfo};

use super::identity::BotIdentity;

#[derive(Clone, Serialize, Deserialize)]
pub struct ChannelSender {
    pub sender_type: String,
    pub tenant_key: String,
    pub user_id: Option<UserIdentity>,
    /// Whether this sender is an agent employee, when reported.
    pub is_agent: Option<bool>,
}

redacted_debug!(ChannelSender);

impl ChannelSender {
    pub(super) fn matches_any(
        &self,
        allowlist: &HashMap<String, HashSet<PersonId>>,
        receiving_tenant: &str,
    ) -> bool {
        let Some(ids) = allowlist.get(receiving_tenant) else {
            return false;
        };
        self.user_id.as_ref().is_some_and(|user| {
            ids.iter().any(|id| {
                (!matches!(id, PersonId::UserId(_)) || self.tenant_key == receiving_tenant)
                    && id.matches(user)
            })
        })
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct ChannelMention {
    pub key: String,
    pub id: Option<UserIdentity>,
    pub mentioned_type: String,
    pub name: String,
    pub tenant_key: String,
    /// Matched to the receiving bot during channel admission.
    pub is_bot: bool,
    /// Whether the mentioned user is an agent employee, when reported.
    pub is_agent: Option<bool>,
}

redacted_debug!(ChannelMention);

impl ChannelMention {
    fn is_mention_all(&self) -> bool {
        matches!(
            self.mentioned_type.as_str(),
            "all" | "mention_all" | "at_all" | "user_all"
        ) || self.key == "@_all"
    }
}

/// App delivery context from the authenticated event envelope. A sender can
/// belong to a different tenant, especially in an external group.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[non_exhaustive]
pub struct ChannelContext {
    /// Application configured on the channel.
    pub app_id: AppId,
    /// Receiving tenant from the header or the manual admission call.
    pub tenant_key: String,
    /// Platform event identifier when the envelope supplies one.
    pub event_id: Option<String>,
}

redacted_debug!(ChannelContext);

#[derive(Clone, Serialize, Deserialize)]
pub struct NormalizedMessage {
    /// Present for channel delivery. Bare payload conversion has no envelope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<ChannelContext>,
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
    /// A visible structured mention of everyone, resolved during admission.
    pub mention_all: bool,
    /// A visible mention of this tenant's bot, resolved during admission.
    pub mentioned_bot: bool,
}

redacted_debug!(NormalizedMessage);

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
        Ok(Self {
            context: None,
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
            mention_all: false,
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

    pub(super) fn apply_bot_identity(&mut self, identity: &BotIdentity, receiving_tenant: &str) {
        if self.mentions.is_empty() {
            return;
        }
        // Only a structured mention with an actual, visible body reference
        // can participate in admission. Never inspect the display name or
        // expand the preview, where prose and code look like genuine mentions.
        let Ok(body) = self.decode_content(&DecodeOptions::default().max_text_bytes(0)) else {
            return;
        };
        let mut keys: HashMap<_, _> = body
            .mentions()
            .map(|entry| (entry.key.clone(), 0usize))
            .collect();
        drop(body);
        // Repeated references to the same user are fine. Ambiguous metadata
        // for a single placeholder cannot establish whom it addresses.
        for mention in &self.mentions {
            if let Some(count) = keys.get_mut(&mention.key) {
                *count += 1;
            }
        }
        let post = self.message_type == MessageType::POST;
        for mention in &mut self.mentions {
            if mention.is_mention_all() {
                if matches!(mention.key.as_str(), "@_all" | "all")
                    && (keys.contains_key("@_all") || keys.contains_key("all"))
                {
                    self.mention_all = true;
                }
                continue;
            }
            let Some(id) = &mention.id else {
                continue;
            };
            if !identity.matches_user(id, mention.tenant_key == receiving_tenant) {
                continue;
            }
            let placeholder = keys.get(&mention.key) == Some(&1)
                && mention.key.strip_prefix("@_user_").is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit())
                });
            // The Markdown representation of a post can replace a numbered
            // placeholder with the open ID in a structured <at> tag.
            let open_reference = post
                && id.open_id().is_some_and(|open| {
                    keys.contains_key(open.as_str())
                        && identity.open_id.as_ref().is_none_or(|bot| bot == open)
                });
            if placeholder || open_reference {
                mention.is_bot = true;
                self.mentioned_bot = true;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReactionAction {
    Created,
    Deleted,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct NormalizedReaction {
    /// Receiving app and tenant, independent of the operator's own app.
    pub context: ChannelContext,
    pub action: ReactionAction,
    pub message_id: ReceivedId<MessageId>,
    pub emoji_type: Option<String>,
    pub operator_type: String,
    pub user_id: Option<UserIdentity>,
    pub app_id: ReceivedId<AppId>,
    pub action_time: String,
}

redacted_debug!(NormalizedReaction);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BotMembershipAction {
    Added,
    Deleted,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct BotMembership {
    /// Receiving app and tenant, independent of the operator's tenant.
    pub context: ChannelContext,
    pub action: BotMembershipAction,
    pub chat_id: ReceivedId<ChatId>,
    pub operator_id: Option<UserIdentity>,
    pub external: bool,
    pub operator_tenant_key: String,
    pub name: String,
    /// Localized chat names from the membership event.
    pub i18n_names: Option<I18nNames>,
}

redacted_debug!(BotMembership);

/// A card action shared by channel observers and the channel responder.
///
/// Save only the authorized fields your application needs. The callback
/// can carry a credential, and the wire format omits the receiving tenant
/// and event ID. A stored action cannot establish delivery context.
///
/// ```compile_fail,E0277
/// use larksuite_oapi_sdk_rs::channel::NormalizedCardAction;
///
/// fn save(action: &NormalizedCardAction) {
///     let _ = serde_json::to_vec(action);
/// }
/// ```
///
/// ```compile_fail,E0277
/// use larksuite_oapi_sdk_rs::channel::NormalizedCardAction;
///
/// let _ = serde_json::from_str::<NormalizedCardAction>(r#"{"action_tag":"button"}"#);
/// ```
#[derive(Clone, PartialEq)]
pub struct NormalizedCardAction(CardActionTriggerRequest);

redacted_debug!(NormalizedCardAction);

impl NormalizedCardAction {
    pub(super) fn new(request: CardActionTriggerRequest) -> Self {
        Self(request)
    }

    /// Borrow the complete callback, including any envelope fields supplied
    /// by the dispatcher. Keep the optional update token private.
    pub fn as_request(&self) -> &CardActionTriggerRequest {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub enum RejectReason {
    /// The event did not contain usable message identifiers.
    InvalidIdentifier,
    /// Manual admission did not receive a trusted app tenant.
    MissingTenant,
    /// No usable bot identity was available for this tenant.
    IdentityUnavailable,
    /// The sender matches the channel bot in a known identifier namespace.
    SelfSender,
    /// The sender was explicitly reported as an agent employee.
    AgentSender,
    /// No policy is defined for a missing or unrecognized chat type.
    UnknownChatType,
    /// A missing or unrecognized sender type cannot establish a user identity.
    UnknownSenderType,
    /// The configured age limit requires a valid message timestamp.
    InvalidCreateTime,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RejectEvent {
    /// Stable policy outcome, independent of user-controlled message text.
    pub reason: RejectReason,
    /// The checked message ID, when available.
    pub event_key: Option<MessageId>,
    /// Receiving app and tenant. Manual checks can fail before context exists.
    pub context: Option<ChannelContext>,
}

impl NormalizedMessage {
    pub(super) fn rejected(self, reason: RejectReason) -> RejectEvent {
        RejectEvent {
            reason,
            event_key: Some(self.message_id),
            context: self.context,
        }
    }
}

/// An in-process notification. Cloning it shares the delivered object.
/// Use a versioned application record for storage or queues.
///
/// ```compile_fail,E0277
/// use larksuite_oapi_sdk_rs::channel::ChannelEvent;
///
/// fn save(event: &ChannelEvent) {
///     let _ = serde_json::to_vec(event);
/// }
/// ```
///
/// ```compile_fail,E0277
/// use larksuite_oapi_sdk_rs::channel::ChannelEvent;
///
/// let _ = serde_json::from_str::<ChannelEvent>(r#"{"CardAction":{}}"#);
/// ```
#[derive(Debug, Clone)]
pub enum ChannelEvent {
    Message(Arc<NormalizedMessage>),
    Reaction(Arc<NormalizedReaction>),
    BotMembership(Arc<BotMembership>),
    CardAction(Arc<NormalizedCardAction>),
    Rejected(Arc<RejectEvent>),
}

#[derive(Debug, Clone)]
pub enum ChannelDecision<T> {
    Accepted(T),
    Rejected(RejectEvent),
}
