use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

use crate::event::{CardActionTriggerResponse, EventDispatcher};
use crate::{LarkClient, LarkError};

use super::handler::{ChannelHandlers, register_channel_handlers};
use super::identity::{BotIdentity, BotIdentityCacheConfig};
use super::policy::ChannelPolicy;
use super::runtime::Channel;
use super::state::ChannelState;
use super::types::{
    BotMembership, ChannelEvent, NormalizedCardAction, NormalizedMessage, NormalizedReaction,
    RejectEvent,
};

type LifecycleCallback = Arc<dyn Fn() + Send + Sync>;
type ErrorCallback = Arc<dyn Fn(&LarkError) + Send + Sync>;

/// Register channel handlers and configure the connection before building.
#[must_use]
pub struct ChannelBuilder<'a> {
    client: &'a LarkClient,
    dispatcher: EventDispatcher,
    policy: ChannelPolicy,
    bot_identity_cache: BotIdentityCacheConfig,
    bot_identities: Vec<(String, BotIdentity)>,
    handlers: ChannelHandlers,
    domain: Option<String>,
    headers: HashMap<String, String>,
    auto_reconnect: bool,
    log_level: Option<tracing::Level>,
    on_ready: Option<LifecycleCallback>,
    on_error: Option<ErrorCallback>,
    on_reconnecting: Option<LifecycleCallback>,
    on_reconnected: Option<LifecycleCallback>,
    on_disconnected: Option<LifecycleCallback>,
}

impl<'a> ChannelBuilder<'a> {
    pub fn new(client: &'a LarkClient, dispatcher: EventDispatcher) -> Self {
        Self {
            client,
            dispatcher,
            policy: ChannelPolicy::default(),
            bot_identity_cache: BotIdentityCacheConfig::default(),
            bot_identities: Vec::new(),
            handlers: ChannelHandlers::default(),
            domain: None,
            headers: HashMap::new(),
            auto_reconnect: true,
            log_level: None,
            on_ready: None,
            on_error: None,
            on_reconnecting: None,
            on_reconnected: None,
            on_disconnected: None,
        }
    }

    pub fn policy(mut self, policy: ChannelPolicy) -> Self {
        self.policy = policy;
        self
    }

    pub fn bot_identity_cache(mut self, config: BotIdentityCacheConfig) -> Self {
        self.bot_identity_cache = config;
        self
    }

    /// Pin a trusted identity for one receiving tenant. Explicit identities
    /// consume cache capacity and never trigger automatic lookups.
    pub fn bot_identity(mut self, tenant: impl Into<String>, identity: BotIdentity) -> Self {
        self.bot_identities.push((tenant.into(), identity));
        self
    }

    /// All message handlers and observers share the same checked message.
    pub fn on_message<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(Arc<NormalizedMessage>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), LarkError>> + Send + 'static,
    {
        self.handlers
            .messages
            .push(Arc::new(move |event| Box::pin(handler(event))));
        self
    }

    pub fn on_reaction<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(Arc<NormalizedReaction>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), LarkError>> + Send + 'static,
    {
        self.handlers
            .reactions
            .push(Arc::new(move |event| Box::pin(handler(event))));
        self
    }

    pub fn on_bot_membership<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(Arc<BotMembership>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), LarkError>> + Send + 'static,
    {
        self.handlers
            .bot_memberships
            .push(Arc::new(move |event| Box::pin(handler(event))));
        self
    }

    /// Observe the complete card action before the channel acknowledges it.
    /// Borrow its protocol fields with [NormalizedCardAction::as_request].
    /// An explicit dispatcher callback takes precedence and owns the reply.
    pub fn on_card_action<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(Arc<NormalizedCardAction>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), LarkError>> + Send + 'static,
    {
        self.handlers
            .card_actions
            .push(Arc::new(move |event| Box::pin(handler(event))));
        self
    }

    /// Supply the only reply to a card action, after all observers succeed.
    /// Borrow the shared callback with [NormalizedCardAction::as_request].
    /// A responder already registered on the dispatcher conflicts at build time.
    pub fn respond_to_card_action<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(Arc<NormalizedCardAction>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<CardActionTriggerResponse, LarkError>> + Send + 'static,
    {
        self.handlers
            .responders
            .push(Arc::new(move |action| Box::pin(handler(action))));
        self
    }

    pub fn on_rejected<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(Arc<RejectEvent>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), LarkError>> + Send + 'static,
    {
        self.handlers
            .rejected
            .push(Arc::new(move |event| Box::pin(handler(event))));
        self
    }

    /// Observe each supported [ChannelEvent] after its typed handlers.
    pub fn on_event<F, Fut>(mut self, handler: F) -> Self
    where
        F: Fn(ChannelEvent) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(), LarkError>> + Send + 'static,
    {
        self.handlers
            .observers
            .push(Arc::new(move |event| Box::pin(handler(event))));
        self
    }

    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = Some(domain.into());
        self
    }

    pub fn headers(mut self, headers: HashMap<String, String>) -> Self {
        self.headers = headers;
        self
    }

    pub fn auto_reconnect(mut self, enable: bool) -> Self {
        self.auto_reconnect = enable;
        self
    }

    pub fn log_level(mut self, level: tracing::Level) -> Self {
        self.log_level = Some(level);
        self
    }

    pub fn on_ready<F>(mut self, handler: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.on_ready = Some(Arc::new(handler));
        self
    }

    pub fn on_error<F>(mut self, handler: F) -> Self
    where
        F: Fn(&LarkError) + Send + Sync + 'static,
    {
        self.on_error = Some(Arc::new(handler));
        self
    }

    pub fn on_reconnecting<F>(mut self, handler: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.on_reconnecting = Some(Arc::new(handler));
        self
    }

    pub fn on_reconnected<F>(mut self, handler: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.on_reconnected = Some(Arc::new(handler));
        self
    }

    pub fn on_disconnected<F>(mut self, handler: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.on_disconnected = Some(Arc::new(handler));
        self
    }

    /// Bind handlers without opening a network connection. Conflicting event
    /// or callback ownership is reported before a transport can start.
    pub fn build(self) -> Result<Channel, LarkError> {
        let app_id = self.client.config().app_id().parse()?;
        let state = Arc::new(ChannelState::new(
            app_id,
            self.policy,
            self.bot_identity_cache,
        ));
        for (tenant, identity) in self.bot_identities {
            state.remember_bot_identity(&tenant, identity)?;
        }
        let dispatcher = register_channel_handlers(
            self.dispatcher,
            self.client.clone(),
            Arc::clone(&state),
            Arc::new(self.handlers),
        )?;

        let mut ws_client = self
            .client
            .ws_client(dispatcher)
            .auto_reconnect(self.auto_reconnect);
        if let Some(domain) = self.domain {
            ws_client = ws_client.domain(domain);
        }
        if !self.headers.is_empty() {
            ws_client = ws_client.headers(self.headers);
        }
        if let Some(level) = self.log_level {
            ws_client = ws_client.log_level(level);
        }
        if let Some(handler) = self.on_ready {
            ws_client = ws_client.on_ready(move || handler());
        }
        if let Some(handler) = self.on_error {
            ws_client = ws_client.on_error(move |err| handler(err));
        }
        if let Some(handler) = self.on_reconnecting {
            ws_client = ws_client.on_reconnecting(move || handler());
        }
        if let Some(handler) = self.on_reconnected {
            ws_client = ws_client.on_reconnected(move || handler());
        }
        if let Some(handler) = self.on_disconnected {
            ws_client = ws_client.on_disconnected(move || handler());
        }

        Ok(Channel {
            client: self.client.clone(),
            ws_client,
            state,
        })
    }
}
