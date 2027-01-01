use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::event::EventHeader;
use crate::events::im::P2MessageReceiveV1;
use crate::id::{AppId, MessageId};
use crate::{EventError, LarkClient, LarkError, RequestOption};

use super::identity::{BotIdentity, BotIdentityCache, BotIdentityCacheConfig, check_tenant};
use super::policy::{ChannelPolicy, DmMode};
use super::types::{ChannelContext, ChannelDecision, NormalizedMessage, RejectEvent, RejectReason};
use super::util::lock;

/// One channel owns exactly one app. Identity lookups and message reservations
/// are partitioned again by the receiving tenant within that app.
pub(super) struct ChannelState {
    app_id: AppId,
    policy: Mutex<Arc<ChannelPolicy>>,
    dedup: Mutex<DedupCache>,
    bot_cache: BotIdentityCache,
}

impl ChannelState {
    pub(super) fn new(
        app_id: AppId,
        policy: ChannelPolicy,
        bot_cache_config: BotIdentityCacheConfig,
    ) -> Self {
        Self {
            app_id,
            dedup: Mutex::new(DedupCache::new(policy.dedup_capacity)),
            policy: Mutex::new(Arc::new(policy)),
            bot_cache: BotIdentityCache::new(bot_cache_config),
        }
    }

    pub(super) fn context(&self, header: Option<EventHeader>) -> Result<ChannelContext, LarkError> {
        let header = header.ok_or(EventError::ChannelTenant)?;
        header.check_channel_app(&self.app_id)?;
        check_tenant(&header.tenant_key)?;
        Ok(ChannelContext {
            app_id: self.app_id.clone(),
            tenant_key: header.tenant_key,
            event_id: (!header.event_id.trim().is_empty()).then_some(header.event_id),
        })
    }

    pub(super) fn app_id(&self) -> &AppId {
        &self.app_id
    }

    pub(super) fn policy(&self) -> Arc<ChannelPolicy> {
        Arc::clone(&lock(&self.policy))
    }

    pub(super) fn update_policy(&self, policy: ChannelPolicy) {
        let mut current = lock(&self.policy);
        let capacity = policy.dedup_capacity;
        *current = Arc::new(policy);
        lock(&self.dedup).resize(capacity);
    }

    pub(super) fn accept_message(
        &self,
        tenant_key: &str,
        event: P2MessageReceiveV1,
    ) -> ChannelDecision<NormalizedMessage> {
        let Ok(mut message) = NormalizedMessage::from_event(event) else {
            return ChannelDecision::Rejected(RejectEvent {
                reason: RejectReason::InvalidIdentifier,
                event_key: None,
                context: None,
            });
        };
        if check_tenant(tenant_key).is_err() {
            return ChannelDecision::Rejected(message.rejected(RejectReason::MissingTenant));
        }
        message.context = Some(ChannelContext {
            app_id: self.app_id.clone(),
            tenant_key: tenant_key.to_owned(),
            event_id: None,
        });
        let policy = self.policy();
        let DeliveryOutcome::Reserved(delivery) =
            self.reserve(tenant_key, &message.message_id, &policy)
        else {
            return ChannelDecision::Rejected(message.rejected(RejectReason::Duplicate));
        };
        let Some(identity) = self.bot_cache.cached(tenant_key) else {
            return ChannelDecision::Rejected(message.rejected(RejectReason::IdentityUnavailable));
        };
        let rejection = Self::evaluate_message(&mut message, &identity, &policy, tenant_key);
        delivery.complete();
        match rejection {
            Some(reason) => ChannelDecision::Rejected(message.rejected(reason)),
            None => ChannelDecision::Accepted(message),
        }
    }

    pub(super) fn reserve(
        &self,
        tenant_key: &str,
        message_id: &MessageId,
        policy: &ChannelPolicy,
    ) -> DeliveryOutcome<'_> {
        let mut delivery = Delivery {
            cache: &self.dedup,
            key: None,
        };
        if policy.reject_duplicates {
            let key = DeliveryId {
                tenant_key: tenant_key.to_owned(),
                message_id: message_id.clone(),
            };
            let mut cache = lock(&self.dedup);
            if cache.seen.contains(&key) {
                return DeliveryOutcome::Duplicate;
            }
            if !cache.pending.insert(key.clone()) {
                return DeliveryOutcome::Pending;
            }
            delivery.key = Some(key);
        }
        DeliveryOutcome::Reserved(delivery)
    }

    pub(super) fn evaluate_message(
        message: &mut NormalizedMessage,
        identity: &BotIdentity,
        policy: &ChannelPolicy,
        tenant: &str,
    ) -> Option<RejectReason> {
        if let Some(max_age) = policy.max_event_age {
            let Ok(created) = message.create_time.parse::<u64>() else {
                return Some(RejectReason::InvalidCreateTime);
            };
            let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) else {
                return Some(RejectReason::InvalidCreateTime);
            };
            if now.as_millis().saturating_sub(u128::from(created)) > max_age.as_millis() {
                return Some(RejectReason::Stale);
            }
        }

        if message
            .sender
            .user_id
            .as_ref()
            .is_some_and(|user| identity.matches_user(user, message.sender.tenant_key == tenant))
        {
            return Some(RejectReason::SelfSender);
        }

        if !policy.allow_agent_senders
            && (message.sender.is_agent == Some(true) || message.sender.sender_type == "agent")
        {
            return Some(RejectReason::AgentSender);
        }

        match message.sender.sender_type.as_str() {
            "app" | "bot" if !policy.allow_bot_senders => return Some(RejectReason::BotSender),
            "user" | "agent" | "app" | "bot" => {}
            _ => return Some(RejectReason::UnknownSenderType),
        }

        if let Some(allowed) = &policy.allowed_message_types
            && !allowed.contains(&message.message_type)
        {
            return Some(RejectReason::MessageType);
        }

        if let Some(allowed) = &policy.sender_allowlist
            && !message.sender.matches_any(allowed, tenant)
        {
            return Some(RejectReason::SenderNotAllowed);
        }

        message.apply_bot_identity(identity, tenant);
        match message.chat_type.as_str() {
            "group" => Self::evaluate_group_policy(message, policy),
            "p2p" => Self::evaluate_dm_policy(message, policy, tenant),
            _ => Some(RejectReason::UnknownChatType),
        }
    }

    fn evaluate_group_policy(
        message: &NormalizedMessage,
        policy: &ChannelPolicy,
    ) -> Option<RejectReason> {
        if let Some(allowed) = &policy.group_allowlist
            && !message
                .chat_id
                .as_ref()
                .is_some_and(|chat_id| allowed.contains(chat_id))
        {
            return Some(RejectReason::GroupNotAllowed);
        }

        if policy.require_mention && !message.mentioned_bot && !message.mention_all {
            return Some(RejectReason::NoMention);
        }

        if message.mention_all && !policy.respond_to_mention_all {
            return Some(RejectReason::MentionAll);
        }

        None
    }

    fn evaluate_dm_policy(
        message: &NormalizedMessage,
        policy: &ChannelPolicy,
        tenant: &str,
    ) -> Option<RejectReason> {
        match policy.dm_mode {
            DmMode::Open => None,
            DmMode::Disabled => Some(RejectReason::DmDisabled),
            DmMode::Allowlist => {
                let allowed = policy
                    .dm_allowlist
                    .as_ref()
                    .is_some_and(|ids| message.sender.matches_any(ids, tenant));
                if allowed {
                    None
                } else {
                    Some(RejectReason::SenderNotAllowed)
                }
            }
        }
    }

    pub(super) fn remember_bot_identity(
        &self,
        tenant_key: &str,
        identity: BotIdentity,
    ) -> Result<(), LarkError> {
        self.bot_cache.remember(&self.app_id, tenant_key, identity)
    }

    pub(super) async fn get_bot_identity(
        &self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<BotIdentity, LarkError> {
        if client.config().app_id() != self.app_id.as_str() {
            return Err(EventError::ChannelApp.into());
        }
        self.bot_cache.get(client, option).await
    }
}

pub(super) enum DeliveryOutcome<'a> {
    Reserved(Delivery<'a>),
    Duplicate,
    Pending,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
struct DeliveryId {
    tenant_key: String,
    message_id: MessageId,
}

// Only the ID is reserved while callbacks run. Dropping their future releases it.
pub(super) struct Delivery<'a> {
    cache: &'a Mutex<DedupCache>,
    key: Option<DeliveryId>,
}

impl Delivery<'_> {
    pub(super) fn complete(mut self) {
        if let Some(key) = self.key.take() {
            let mut cache = lock(self.cache);
            cache.pending.remove(&key);
            cache.insert(key);
        }
    }
}

impl Drop for Delivery<'_> {
    fn drop(&mut self) {
        if let Some(key) = &self.key {
            lock(self.cache).pending.remove(key);
        }
    }
}

#[derive(Debug)]
struct DedupCache {
    pending: HashSet<DeliveryId>,
    capacity: usize,
    seen: HashSet<DeliveryId>,
    order: VecDeque<DeliveryId>,
}

impl DedupCache {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            pending: HashSet::new(),
            seen: HashSet::new(),
            order: VecDeque::new(),
        }
    }

    fn resize(&mut self, capacity: usize) {
        self.capacity = capacity.max(1);
        while self.order.len() > self.capacity {
            if let Some(old) = self.order.pop_front() {
                self.seen.remove(&old);
            }
        }
    }

    fn insert(&mut self, key: DeliveryId) {
        self.seen.insert(key.clone());
        self.order.push_back(key);
        self.resize(self.capacity);
    }
}
