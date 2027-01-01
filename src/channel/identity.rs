use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::constants::AccessTokenType;
use crate::id::{AppId, OpenId, UnionId, UserId, UserIdentity};
use crate::req::ApiReq;
use crate::{EventError, LarkClient, LarkError, RequestOption};

use super::util::lock;

/// Bounds for one channel's app-scoped bot identity cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotIdentityCacheConfig {
    /// Fresh lifetime of a successful lookup. Zero selects 30 minutes.
    pub ttl: Duration,
    /// Cooldown after a failed lookup. The minimum is 30 seconds.
    pub min_refresh_interval: Duration,
    /// Extra lifetime after expiry during which a failed refresh may reuse the
    /// same tenant's old identity. Disabled by default.
    pub max_stale: Duration,
    /// Maximum number of tenant entries, including pinned and pending lookups.
    pub capacity: usize,
}

impl Default for BotIdentityCacheConfig {
    fn default() -> Self {
        Self {
            ttl: Duration::from_secs(30 * 60),
            min_refresh_interval: Duration::from_secs(60),
            max_stale: Duration::ZERO,
            capacity: 256,
        }
    }
}

impl BotIdentityCacheConfig {
    pub(super) fn normalized(mut self) -> Self {
        let defaults = Self::default();
        if self.ttl.is_zero() {
            self.ttl = defaults.ttl;
        }
        if self.min_refresh_interval.is_zero() {
            self.min_refresh_interval = defaults.min_refresh_interval;
        }
        self.min_refresh_interval = self.min_refresh_interval.max(Duration::from_secs(30));
        self.capacity = self.capacity.max(1);
        self
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotIdentity {
    pub app_id: Option<AppId>,
    pub open_id: Option<OpenId>,
    pub user_id: Option<UserId>,
    pub union_id: Option<UnionId>,
    pub name: Option<String>,
    pub activate_status: Option<i64>,
}

redacted_debug!(BotIdentity);

impl BotIdentity {
    pub(super) fn matches_user(&self, user: &UserIdentity, same_tenant: bool) -> bool {
        self.open_id
            .as_ref()
            .is_some_and(|id| user.open_id() == Some(id))
            || same_tenant
                && self
                    .user_id
                    .as_ref()
                    .is_some_and(|id| user.user_id() == Some(id))
            || self
                .union_id
                .as_ref()
                .is_some_and(|id| user.union_id() == Some(id))
    }

    fn usable(&self) -> bool {
        self.open_id.is_some() || self.user_id.is_some() || self.union_id.is_some()
    }
}

pub(super) fn check_tenant(tenant: &str) -> Result<(), LarkError> {
    if tenant.is_empty() || tenant.contains(|c: char| c.is_whitespace() || c.is_control()) {
        return Err(EventError::ChannelTenant.into());
    }
    Ok(())
}

/// A channel is bound to one client app. Only the verified envelope tenant
/// varies within that app. Never use the sender's tenant as the cache key.
pub(super) struct BotIdentityCache {
    config: BotIdentityCacheConfig,
    slots: Mutex<HashMap<String, Arc<Slot>>>,
}

#[derive(Default)]
struct Slot {
    refresh: tokio::sync::Mutex<()>,
    snapshot: Mutex<Snapshot>,
}

#[derive(Default)]
struct Snapshot {
    pinned: bool,
    identity: Option<(Instant, BotIdentity)>,
    failure: Option<(Instant, LarkError)>,
}

impl Snapshot {
    fn read(&self, config: &BotIdentityCacheConfig) -> Option<Result<BotIdentity, LarkError>> {
        if let Some((at, identity)) = &self.identity
            && (self.pinned || at.elapsed() < config.ttl)
        {
            return Some(Ok(identity.clone()));
        }
        let (failed_at, error) = self.failure.as_ref()?;
        if failed_at.elapsed() >= config.min_refresh_interval {
            return None;
        }
        if let Some((at, identity)) = &self.identity
            && at.elapsed() < config.ttl.saturating_add(config.max_stale)
        {
            return Some(Ok(identity.clone()));
        }
        Some(Err(error.clone()))
    }
}

impl BotIdentityCache {
    pub(super) fn new(config: BotIdentityCacheConfig) -> Self {
        Self {
            config: config.normalized(),
            slots: Mutex::new(HashMap::new()),
        }
    }

    fn slot(&self, tenant: &str) -> Result<Arc<Slot>, LarkError> {
        check_tenant(tenant)?;
        let mut slots = lock(&self.slots);
        if let Some(slot) = slots.get(tenant) {
            return Ok(Arc::clone(slot));
        }
        if slots.len() >= self.config.capacity {
            // A live owner holds the slot while accessing or refreshing it.
            // Never evict a pinned entry or split an in-flight lookup.
            let oldest = slots
                .iter()
                .filter(|(_, slot)| Arc::strong_count(slot) == 1)
                .filter_map(|(key, slot)| {
                    let snapshot = lock(&slot.snapshot);
                    let at = snapshot
                        .failure
                        .as_ref()
                        .map(|(at, _)| *at)
                        .or_else(|| snapshot.identity.as_ref().map(|(at, _)| *at));
                    (!snapshot.pinned).then_some((key, at))
                })
                .min_by_key(|(_, at)| *at)
                .map(|(key, _)| key.clone())
                .ok_or(EventError::BotIdentityCapacity)?;
            slots.remove(&oldest);
        }
        let slot = Arc::new(Slot::default());
        slots.insert(tenant.to_owned(), Arc::clone(&slot));
        Ok(slot)
    }

    pub(super) fn remember(
        &self,
        app: &AppId,
        tenant: &str,
        identity: BotIdentity,
    ) -> Result<(), LarkError> {
        if !identity.usable() {
            return Err(LarkError::missing_parameter("bot identity"));
        }
        if identity.app_id.as_ref().is_some_and(|id| id != app) {
            return Err(EventError::ChannelApp.into());
        }
        let slot = self.slot(tenant)?;
        *lock(&slot.snapshot) = Snapshot {
            pinned: true,
            identity: Some((Instant::now(), identity)),
            failure: None,
        };
        Ok(())
    }

    pub(super) fn cached(&self, tenant: &str) -> Option<BotIdentity> {
        let slot = lock(&self.slots).get(tenant).cloned()?;
        lock(&slot.snapshot).read(&self.config)?.ok()
    }

    pub(super) async fn get(
        &self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<BotIdentity, LarkError> {
        let slot = self.slot(option.tenant_key.as_deref().unwrap_or_default())?;
        if let Some(result) = lock(&slot.snapshot).read(&self.config) {
            return result;
        }

        // Serialize only this tenant's network refresh. Cancellation drops
        // the guard, allowing the next waiter to retry without a stale lock.
        let _guard = slot.refresh.lock().await;
        if let Some(result) = lock(&slot.snapshot).read(&self.config) {
            return result;
        }

        let result = fetch_bot_identity(client, option).await;
        let mut snapshot = lock(&slot.snapshot);
        // A caller can explicitly configure the bot while the request runs.
        if snapshot.pinned
            && let Some((_, identity)) = &snapshot.identity
        {
            return Ok(identity.clone());
        }
        match result {
            Ok(identity) => {
                snapshot.identity = Some((Instant::now(), identity.clone()));
                snapshot.failure = None;
                Ok(identity)
            }
            Err(error) => {
                snapshot.failure = Some((Instant::now(), error.clone()));
                snapshot.read(&self.config).unwrap_or(Err(error))
            }
        }
    }
}

#[derive(Debug, Deserialize)]
struct BotInfoResp {
    #[serde(default, rename = "code")]
    _code: i64,
    #[serde(default)]
    bot: Option<BotInfo>,
}

#[derive(Debug, Deserialize)]
struct BotInfo {
    #[serde(default)]
    app_id: Option<AppId>,
    #[serde(default)]
    open_id: Option<OpenId>,
    #[serde(default)]
    user_id: Option<UserId>,
    #[serde(default)]
    union_id: Option<UnionId>,
    #[serde(default)]
    app_name: Option<String>,
    #[serde(default)]
    activate_status: Option<i64>,
}

pub(super) async fn fetch_bot_identity(
    client: &LarkClient,
    option: &RequestOption,
) -> Result<BotIdentity, LarkError> {
    let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/bot/v3/info");
    api_req.supported_access_token_types = vec![AccessTokenType::Tenant];
    let resp = client.raw_request(&api_req, option).await?;
    if let Some(error) = resp.private_rejection("bot info request rejected") {
        return Err(error.into());
    }
    if resp.status_code != 200 {
        return Err(resp.status_error());
    }
    let parsed: BotInfoResp = resp.decode_private()?;
    let bot = parsed.bot.ok_or_else(|| resp.missing_field("bot"))?;
    let identity = BotIdentity {
        app_id: bot.app_id,
        open_id: bot.open_id,
        user_id: bot.user_id,
        union_id: bot.union_id,
        name: bot.app_name,
        activate_status: bot.activate_status,
    };
    if !identity.usable() {
        return Err(resp.missing_field("bot.open_id"));
    }
    if identity
        .app_id
        .as_ref()
        .is_some_and(|id| id.as_str() != client.config().app_id())
    {
        return Err(resp.invalid_field("bot.app_id", crate::ResponseFieldFailure::Conflict));
    }
    Ok(identity)
}
