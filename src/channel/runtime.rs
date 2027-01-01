use std::sync::Arc;

use crate::event::EventDispatcher;
use crate::events::im::P2MessageReceiveV1;
use crate::ws::{WsClient, WsClientControl};
use crate::{LarkClient, LarkError, RequestOption};

use super::builder::ChannelBuilder;
use super::identity::BotIdentity;
use super::policy::ChannelPolicy;
use super::state::ChannelState;
use super::types::{ChannelDecision, NormalizedMessage};

/// Inbound event policy, tenant-scoped identity and in-process delivery state.
pub struct Channel {
    pub(super) client: LarkClient,
    pub(super) ws_client: WsClient,
    pub(super) state: Arc<ChannelState>,
}

impl Channel {
    pub fn builder(client: &LarkClient, dispatcher: EventDispatcher) -> ChannelBuilder<'_> {
        ChannelBuilder::new(client, dispatcher)
    }

    /// Share the registered HTTP dispatcher and the channel's delivery state.
    /// HTTP requests still pass through webhook verification and decryption.
    pub fn dispatcher(&self) -> Arc<EventDispatcher> {
        self.ws_client.dispatcher()
    }

    /// Obtain the WebSocket lifecycle handle before moving the channel into `start`.
    pub fn control(&self) -> WsClientControl {
        self.ws_client.control()
    }

    /// Run until shutdown or a terminal connection failure.
    pub async fn start(self) -> Result<(), LarkError> {
        self.ws_client.start().await
    }

    /// Pin this tenant's identity, replacing any previous lookup or explicit value.
    pub fn remember_bot_identity(
        &self,
        tenant_key: &str,
        identity: BotIdentity,
    ) -> Result<(), LarkError> {
        self.state.remember_bot_identity(tenant_key, identity)
    }

    pub fn policy(&self) -> ChannelPolicy {
        self.state.policy().as_ref().clone()
    }

    pub fn update_policy(&self, policy: ChannelPolicy) {
        self.state.update_policy(policy);
    }

    /// Apply policy without network I/O. Supply the verified receiving tenant,
    /// which may differ from the sender's. Fetch or configure its bot first.
    /// Accepted messages and policy rejections are immediately remembered.
    pub fn accept_message(
        &self,
        tenant_key: &str,
        event: P2MessageReceiveV1,
    ) -> ChannelDecision<NormalizedMessage> {
        self.state.accept_message(tenant_key, event)
    }

    /// Resolve the bot for the tenant specified in `option.tenant_key`.
    pub async fn get_bot_identity(&self, option: &RequestOption) -> Result<BotIdentity, LarkError> {
        self.state.get_bot_identity(&self.client, option).await
    }
}
