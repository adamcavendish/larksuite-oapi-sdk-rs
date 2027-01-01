use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::constants::AccessTokenType;
use crate::id::{AppId, OpenId, UnionId, UserId, UserIdentity};
use crate::req::ApiReq;
use crate::{LarkClient, LarkError, RequestOption};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotIdentityCacheConfig {
    pub ttl: Duration,
    pub min_refresh_interval: Duration,
}

impl Default for BotIdentityCacheConfig {
    fn default() -> Self {
        Self {
            ttl: Duration::from_secs(30 * 60),
            min_refresh_interval: Duration::from_secs(60),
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
        self
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BotIdentity {
    pub app_id: Option<AppId>,
    pub open_id: Option<OpenId>,
    pub user_id: Option<UserId>,
    pub union_id: Option<UnionId>,
    pub name: Option<String>,
    pub activate_status: Option<i64>,
}

#[derive(Debug)]
pub(super) struct BotIdentityCache {
    pub(super) identity: Option<BotIdentity>,
    fetched_at: Option<Instant>,
    pub(super) last_failure_at: Option<Instant>,
    config: BotIdentityCacheConfig,
}

impl BotIdentityCache {
    pub(super) fn new(config: BotIdentityCacheConfig) -> Self {
        Self {
            identity: None,
            fetched_at: None,
            last_failure_at: None,
            config: config.normalized(),
        }
    }

    pub(super) fn remember(&mut self, identity: BotIdentity) {
        self.identity = Some(identity);
        self.fetched_at = Some(Instant::now());
        self.last_failure_at = None;
    }

    pub(super) fn fresh(&self) -> Option<BotIdentity> {
        let identity = self.identity.as_ref()?;
        let fetched_at = self.fetched_at?;
        (fetched_at.elapsed() < self.config.ttl).then(|| identity.clone())
    }

    pub(super) fn throttled_stale(&self) -> Option<BotIdentity> {
        let identity = self.identity.as_ref()?;
        let last_failure_at = self.last_failure_at?;
        (last_failure_at.elapsed() < self.config.min_refresh_interval).then(|| identity.clone())
    }

    pub(super) fn matches_user(&self, user: Option<&UserIdentity>) -> bool {
        let Some(user) = user else {
            return false;
        };
        self.identity.as_ref().is_some_and(|identity| {
            identity
                .open_id
                .as_ref()
                .is_some_and(|id| user.open_id() == Some(id))
                || identity
                    .user_id
                    .as_ref()
                    .is_some_and(|id| user.user_id() == Some(id))
                || identity
                    .union_id
                    .as_ref()
                    .is_some_and(|id| user.union_id() == Some(id))
        })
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
    Ok(BotIdentity {
        app_id: bot.app_id,
        open_id: bot.open_id,
        user_id: bot.user_id,
        union_id: bot.union_id,
        name: bot.app_name,
        activate_status: bot.activate_status,
    })
}
