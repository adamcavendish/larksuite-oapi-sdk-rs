use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cache::Cache;
use crate::config::Config;
use crate::constants::{
    APP_ACCESS_TOKEN_INTERNAL_URL_PATH, APP_ACCESS_TOKEN_KEY_PREFIX, APP_ACCESS_TOKEN_URL_PATH,
    APP_TICKET_KEY_PREFIX, APPLY_APP_TICKET_PATH, AccessTokenType, AppType,
    CLIENT_ASSERTION_TYPE_JWT_BEARER, EXPIRY_DELTA_SECONDS, GRANT_TYPE_CLIENT_CREDENTIALS,
    GRANT_TYPE_JWT_BEARER, OAUTH_TOKEN_URL_PATH, TENANT_ACCESS_TOKEN_INTERNAL_URL_PATH,
    TENANT_ACCESS_TOKEN_KEY_PREFIX, TENANT_ACCESS_TOKEN_URL_PATH,
};
use crate::dpop::DPoPKey;
use crate::error::LarkError;
use crate::req::{ApiReq, ReqBody, RequestOption};
use crate::transport;

/// An issued access token together with the protocol metadata needed to send
/// subsequent requests safely.
#[derive(Clone, Debug)]
pub struct IssuedToken {
    pub access_token: String,
    pub token_type: String,
    pub dpop_binding: Option<crate::dpop::DPoPBinding>,
}

impl IssuedToken {
    pub fn bearer(access_token: impl Into<String>) -> Self {
        Self {
            access_token: access_token.into(),
            token_type: "Bearer".into(),
            dpop_binding: None,
        }
    }
}

// ── ClientAssertionProvider (JWT bearer token) ──

/// Optional proxy routing info for the token request.
#[derive(Debug, Clone)]
pub struct TargetInfo {
    /// Proxy service address (e.g. `https://proxy.example.com`).
    pub target_service: String,
    /// URL prefix appended to the proxy address.
    pub target_prefix: String,
}

/// A signed JWT assertion token, optionally paired with proxy routing info.
#[derive(Debug, Clone)]
pub struct Token {
    /// The signed JWT assertion string.
    pub value: String,
    /// Optional proxy routing target.
    pub target_info: Option<TargetInfo>,
}

/// Produces a signed JWT client assertion.
///
/// Implementations must sign a JWT whose `aud` claim matches the given audience
/// and return the compact serialization.
pub trait ClientAssertionProvider: Debug + Send + Sync {
    /// Return a signed JWT assertion for the given audience.
    fn retrieve_token(
        &self,
        aud: &str,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Token, LarkError>> + Send + '_>>;
}

pub struct TokenManager {
    cache: Arc<dyn Cache>,
}

/// Result of a client-assertion tenant token request.
#[derive(Clone)]
pub struct ClientAssertionTenantToken {
    pub access_token: String,
    /// Advisory returned on a fresh issuance, for example when scopes were trimmed.
    /// Cached tokens have no associated advisory and return `None`.
    pub status_message: Option<String>,
    pub token_type: String,
    pub dpop_binding: Option<crate::dpop::DPoPBinding>,
}

impl Debug for ClientAssertionTenantToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientAssertionTenantToken")
            .field("access_token", &"[redacted]")
            .field("status_message", &self.status_message)
            .field("token_type", &self.token_type)
            .finish()
    }
}

impl std::fmt::Debug for TokenManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TokenManager").finish_non_exhaustive()
    }
}

impl TokenManager {
    pub fn new(cache: Arc<dyn Cache>) -> Self {
        Self { cache }
    }

    pub async fn get_app_access_token(
        &self,
        config: &Config,
        app_ticket: Option<&str>,
    ) -> Result<String, LarkError> {
        self.resolve_app_access_token(config, app_ticket, None)
            .await
    }

    pub(crate) async fn resolve_app_access_token(
        &self,
        config: &Config,
        app_ticket: Option<&str>,
        rejected: Option<&str>,
    ) -> Result<String, LarkError> {
        if config.client_assertion_provider.is_some() {
            return Err(LarkError::ClientAssertion(
                "AppAccessToken is not available in ClientAssertion mode".to_string(),
            ));
        }

        let cache_key = app_access_token_cache_key(&config.app_id, &config.app_secret);
        if let Some(token) = self.cache.get(&cache_key).await?
            && usable_token(&token, rejected)
        {
            return Ok(token);
        }

        let resp = match config.app_type {
            AppType::SelfBuilt => self.fetch_self_built_app_token(config).await,
            AppType::Marketplace => {
                let ticket = app_ticket.ok_or_else(|| {
                    LarkError::Token("app ticket is required for marketplace apps".to_string())
                })?;
                self.fetch_marketplace_app_token(config, ticket).await
            }
        }?;
        self.cache_bearer_token(&cache_key, &resp.app_access_token, resp.expire, rejected)
            .await;
        Ok(resp.app_access_token)
    }

    pub async fn get_tenant_access_token(
        &self,
        config: &Config,
        tenant_key: Option<&str>,
        app_ticket: Option<&str>,
    ) -> Result<String, LarkError> {
        self.resolve_tenant_access_token(config, tenant_key, app_ticket, None)
            .await
            .map(|issued| issued.access_token)
    }

    pub(crate) async fn resolve_tenant_access_token(
        &self,
        config: &Config,
        tenant_key: Option<&str>,
        app_ticket: Option<&str>,
        rejected: Option<&str>,
    ) -> Result<IssuedToken, LarkError> {
        if config.client_assertion_provider.is_some() {
            let issued = self
                .get_tenant_token_by_client_assertion(config, tenant_key, rejected)
                .await?;
            return Ok(IssuedToken {
                access_token: issued.access_token,
                token_type: issued.token_type,
                dpop_binding: issued.dpop_binding,
            });
        }

        let cache_key = tenant_access_token_cache_key(
            &config.app_id,
            &config.app_secret,
            tenant_key.unwrap_or_default(),
        );
        if let Some(token) = self.cache.get(&cache_key).await?
            && usable_token(&token, rejected)
        {
            return Ok(IssuedToken::bearer(token));
        }

        let resp = match config.app_type {
            AppType::SelfBuilt => self.fetch_self_built_tenant_token(config).await,
            AppType::Marketplace => {
                let ticket = app_ticket.ok_or_else(|| {
                    LarkError::Token("app ticket is required for marketplace apps".to_string())
                })?;
                self.fetch_marketplace_tenant_token(config, tenant_key, ticket)
                    .await
            }
        }?;
        self.cache_bearer_token(&cache_key, &resp.tenant_access_token, resp.expire, rejected)
            .await;
        Ok(IssuedToken::bearer(resp.tenant_access_token))
    }

    async fn cache_bearer_token(
        &self,
        key: &str,
        token: &str,
        expires_in: u64,
        rejected: Option<&str>,
    ) {
        if !usable_token(token, rejected) {
            return;
        }
        let ttl = Duration::from_secs(expires_in.saturating_sub(EXPIRY_DELTA_SECONDS));
        if let Err(e) = self.cache.set(key, token, ttl).await {
            tracing::warn!("access token save cache: {e}");
        }
    }

    /// Obtain a tenant token and any advisory from the OAuth response.
    ///
    /// Requires a configured client assertion provider. A cache hit has no
    /// response advisory, so `status_message` is `None`.
    pub async fn get_client_assertion_tenant_token(
        &self,
        config: &Config,
        tenant_key: Option<&str>,
    ) -> Result<ClientAssertionTenantToken, LarkError> {
        self.get_tenant_token_by_client_assertion(config, tenant_key, None)
            .await
    }

    async fn fetch_self_built_app_token(
        &self,
        config: &Config,
    ) -> Result<AppAccessTokenResp, LarkError> {
        let body = SelfBuiltTokenReq {
            app_id: &config.app_id,
            app_secret: &config.app_secret,
        };

        let resp = self
            .token_request::<AppAccessTokenResp>(config, APP_ACCESS_TOKEN_INTERNAL_URL_PATH, &body)
            .await?;

        if resp.code != 0 {
            return Err(LarkError::Token(format!(
                "app access token response error: code={}, msg={}",
                resp.code, resp.msg
            )));
        }

        Ok(resp)
    }

    async fn fetch_self_built_tenant_token(
        &self,
        config: &Config,
    ) -> Result<TenantAccessTokenResp, LarkError> {
        let body = SelfBuiltTokenReq {
            app_id: &config.app_id,
            app_secret: &config.app_secret,
        };

        let resp = self
            .token_request::<TenantAccessTokenResp>(
                config,
                TENANT_ACCESS_TOKEN_INTERNAL_URL_PATH,
                &body,
            )
            .await?;

        if resp.code != 0 {
            return Err(LarkError::Token(format!(
                "tenant access token response error: code={}, msg={}",
                resp.code, resp.msg
            )));
        }

        Ok(resp)
    }

    async fn fetch_marketplace_app_token(
        &self,
        config: &Config,
        app_ticket: &str,
    ) -> Result<AppAccessTokenResp, LarkError> {
        let body = MarketplaceAppAccessTokenReq {
            app_id: &config.app_id,
            app_secret: &config.app_secret,
            app_ticket,
        };

        let resp = self
            .token_request::<AppAccessTokenResp>(config, APP_ACCESS_TOKEN_URL_PATH, &body)
            .await?;

        if resp.code != 0 {
            return Err(LarkError::Token(format!(
                "marketplace app access token response error: code={}, msg={}",
                resp.code, resp.msg
            )));
        }

        Ok(resp)
    }

    async fn fetch_marketplace_tenant_token(
        &self,
        config: &Config,
        tenant_key: Option<&str>,
        app_ticket: &str,
    ) -> Result<TenantAccessTokenResp, LarkError> {
        let app_access_token = self.get_app_access_token(config, Some(app_ticket)).await?;

        let body = MarketplaceTenantAccessTokenReq {
            app_access_token: &app_access_token,
            tenant_key: tenant_key.unwrap_or_default(),
        };

        let resp = self
            .token_request::<TenantAccessTokenResp>(config, TENANT_ACCESS_TOKEN_URL_PATH, &body)
            .await?;

        if resp.code != 0 {
            return Err(LarkError::Token(format!(
                "marketplace tenant access token response error: code={}, msg={}",
                resp.code, resp.msg
            )));
        }

        Ok(resp)
    }

    async fn token_request<T: for<'de> Deserialize<'de>>(
        &self,
        config: &Config,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T, LarkError> {
        let mut api_req = ApiReq::new(http::Method::POST, path);
        api_req.body = Some(ReqBody::json(body)?);
        api_req.supported_access_token_types = vec![AccessTokenType::None];

        // Legacy app/tenant token endpoints issue Bearer tokens and do not
        // advertise DPoP token binding. Keep their wire contract unchanged.
        let option = RequestOption::default();
        let api_resp = transport::raw_send(config, &api_req, &option, None).await?;

        if api_resp.status_code != 200 {
            return Err(LarkError::Token(format!(
                "token request failed with status {}",
                api_resp.status_code
            )));
        }

        let resp: T = serde_json::from_slice(&api_resp.raw_body)?;
        Ok(resp)
    }

    async fn oauth_token_request(
        &self,
        config: &Config,
        url: &str,
        body: &impl Serialize,
        extra_headers: Option<http::HeaderMap>,
    ) -> Result<(u16, OAuthTokenResp, Option<DPoPKey>), LarkError> {
        let destination = crate::url_resolver::resolve(config.platform_url_resolver.as_ref(), url)?;
        let url = destination.as_str();
        let mut api_req = ApiReq::new(http::Method::POST, url);
        api_req.body = Some(ReqBody::json(body)?);
        api_req.supported_access_token_types = vec![AccessTokenType::None];

        let (mut option, mut signing_key) = dpop_option(config, url)?;
        if let Some(extra_headers) = extra_headers.as_ref() {
            option
                .headers
                .get_or_insert_with(http::HeaderMap::new)
                .extend(extra_headers.clone());
        }
        let api_resp =
            transport::raw_send_resolved_absolute_url(config, &api_req, &option, None).await?;

        // A policy denial can arrive at a non-200 HTTP status. Preserve its
        // business code rather than reducing it to an HTTP status string.
        let parsed = serde_json::from_slice::<OAuthTokenResp>(&api_resp.raw_body);
        if api_resp.status_code != 200
            && !matches!(&parsed, Ok(resp) if resp.code != 0)
            && !(config.app_type == AppType::Marketplace
                && matches!(&parsed, Ok(resp) if !resp.error.is_empty() || !resp.error_description.is_empty()))
        {
            return Err(LarkError::Token(format!(
                "oauth token request failed with status {}",
                api_resp.status_code
            )));
        }

        let mut parsed = parsed?;
        // Checking for rotation must not generate a replacement for a removed key.
        if let Some(key) = &signing_key
            && config.dpop_key.is_none()
        {
            let current = config
                .dpop_key_store
                .load(&config.dpop_key_id)
                .map_err(|err| LarkError::DPoPBinding(err.to_string()))?;
            if current
                .as_ref()
                .is_none_or(|current| current.thumbprint() != key.thumbprint())
            {
                return Err(LarkError::DPoPBinding(
                    "DPoP key changed during token issuance".into(),
                ));
            }
        }
        if config.app_type != AppType::Marketplace
            && signing_key.is_some()
            && !parsed.token_type.eq_ignore_ascii_case("DPoP")
        {
            if config.dpop_mode == crate::dpop::DPoPMode::Preferred {
                let fallback_option = RequestOption {
                    headers: extra_headers,
                    ..Default::default()
                };
                let plain = transport::raw_send_resolved_absolute_url(
                    config,
                    &api_req,
                    &fallback_option,
                    None,
                )
                .await?;
                signing_key = None;
                parsed = serde_json::from_slice(&plain.raw_body)?;
            } else {
                return Err(LarkError::DPoPBinding(format!(
                    "token endpoint returned {:?} for a DPoP request",
                    parsed.token_type
                )));
            }
        }
        Ok((api_resp.status_code, parsed, signing_key))
    }

    async fn get_tenant_token_by_client_assertion(
        &self,
        config: &Config,
        tenant_key: Option<&str>,
        rejected: Option<&str>,
    ) -> Result<ClientAssertionTenantToken, LarkError> {
        let oauth_base_url = resolve_oauth_base_url(config);
        let aud = match &config.oauth_audience {
            Some(audience) => audience.clone(),
            None => extract_aud_from_url(&oauth_base_url)?,
        };
        let (grant_type, tenant_key) = match config.app_type {
            AppType::Marketplace => (
                GRANT_TYPE_CLIENT_CREDENTIALS,
                tenant_key
                    .filter(|key| !key.trim().is_empty())
                    .ok_or_else(|| LarkError::IllegalParam("tenant key is empty".to_string()))?,
            ),
            AppType::SelfBuilt => (GRANT_TYPE_JWT_BEARER, tenant_key.unwrap_or_default()),
        };
        let token_key = Self::client_assertion_token_cache_key(
            config,
            grant_type,
            tenant_key,
            &oauth_base_url,
            &aud,
        );

        if config.enable_token_cache
            && let Some(token) = self.cache.get(&token_key).await?
        {
            if let Ok(cached) = serde_json::from_str::<CachedIssuedToken>(&token) {
                let binding = if cached.token_type.eq_ignore_ascii_case("DPoP") {
                    config
                        .resolved_dpop_key()?
                        .filter(|key| cached.dpop_jkt.as_deref() == Some(key.thumbprint().as_str()))
                        .map(|key| crate::dpop::DPoPBinding::new(cached.access_token.clone(), key))
                        .transpose()?
                } else {
                    None
                };
                let unusable_dpop = cached.token_type.eq_ignore_ascii_case("DPoP")
                    && (config.dpop_mode == crate::dpop::DPoPMode::Disabled || binding.is_none());
                if usable_token(&cached.access_token, rejected)
                    && !unusable_dpop
                    && (config.dpop_mode != crate::dpop::DPoPMode::Required || binding.is_some())
                {
                    return Ok(ClientAssertionTenantToken {
                        access_token: cached.access_token,
                        status_message: None,
                        token_type: cached.token_type,
                        dpop_binding: binding,
                    });
                }
            } else if config.dpop_mode != crate::dpop::DPoPMode::Required
                && !token.trim_start().starts_with('{')
                && usable_token(&token, rejected)
            {
                return Ok(ClientAssertionTenantToken {
                    access_token: token,
                    status_message: None,
                    token_type: "Bearer".into(),
                    dpop_binding: None,
                });
            }
            // Reissue without deleting a newer value another request may have stored.
        }

        let provider = config.client_assertion_provider.as_ref().ok_or_else(|| {
            LarkError::ClientAssertion("client assertion provider is not configured".to_string())
        })?;
        let assertion = provider.retrieve_token(&aud).await.map_err(|e| {
            LarkError::ClientAssertion(format!("retrieve client assertion token failed: {e}"))
        })?;
        if assertion.value.is_empty() {
            return Err(LarkError::ClientAssertion(
                "client assertion token is empty".to_string(),
            ));
        }

        let request_url = if let Some(ref target) = assertion.target_info {
            format!(
                "{}{}{OAUTH_TOKEN_URL_PATH}",
                target.target_service.trim_end_matches('/'),
                target.target_prefix,
            )
        } else {
            format!(
                "{}{OAUTH_TOKEN_URL_PATH}",
                oauth_base_url.trim_end_matches('/')
            )
        };
        let extra_headers = if assertion.target_info.is_some() {
            let mut headers = http::HeaderMap::new();
            headers.insert(
                crate::constants::HEADER_X_TARGET_SERVICE,
                http::HeaderValue::from_str(&aud)
                    .map_err(|e| LarkError::ClientAssertion(e.to_string()))?,
            );
            Some(headers)
        } else {
            None
        };
        let body = OAuthTokenReq {
            grant_type,
            client_assertion_type: CLIENT_ASSERTION_TYPE_JWT_BEARER,
            client_assertion: &assertion.value,
            client_id: &config.app_id,
            tenant_key: (config.app_type == AppType::Marketplace).then_some(tenant_key),
        };
        let (status_code, resp, signing_key) = self
            .oauth_token_request(config, &request_url, &body, extra_headers)
            .await?;

        if config.app_type == AppType::Marketplace {
            if status_code != 200
                || resp.code != 0
                || !resp.error.is_empty()
                || !resp.error_description.is_empty()
            {
                let mut message = format!("ISV tenant token exchange failed (HTTP {status_code})");
                if !resp.error.is_empty() {
                    message.push_str(&format!(", error: {}", resp.error));
                }
                if !resp.error_description.is_empty() {
                    message.push_str(&format!(", error_description: {}", resp.error_description));
                }
                return Err(LarkError::OAuthTokenRejected {
                    code: resp.code,
                    message,
                    challenge_url: resp
                        .data
                        .as_ref()
                        .and_then(|data| data.challenge_url.clone()),
                    hint: resp.data.as_ref().and_then(|data| data.cli_hint.clone()),
                });
            }
            if resp.access_token.is_empty()
                || resp.expires_in == 0
                || !resp.token_type.eq_ignore_ascii_case("Bearer")
            {
                let message = if resp.access_token.is_empty() {
                    "access_token is empty"
                } else if resp.expires_in == 0 {
                    "expires_in must be positive"
                } else {
                    "token_type must be Bearer"
                };
                return Err(LarkError::ClientAssertion(format!(
                    "invalid ISV tenant token response: {message}"
                )));
            }
        }

        if resp.code != 0 {
            let message = if !resp.error_description.is_empty() {
                &resp.error_description
            } else if !resp.msg.is_empty() {
                &resp.msg
            } else {
                &resp.error
            };
            return Err(LarkError::OAuthTokenRejected {
                code: resp.code,
                message: message.to_string(),
                challenge_url: resp
                    .data
                    .as_ref()
                    .and_then(|data| data.challenge_url.clone()),
                hint: resp.data.as_ref().and_then(|data| data.cli_hint.clone()),
            });
        }
        if resp.access_token.is_empty() {
            let msg = if !resp.error_description.is_empty() {
                &resp.error_description
            } else if !resp.error.is_empty() {
                &resp.error
            } else {
                "oauth token response missing access token"
            };
            return Err(LarkError::ClientAssertion(msg.to_string()));
        }

        let token_type = if resp.token_type.is_empty() {
            "Bearer"
        } else {
            &resp.token_type
        };
        let dpop_binding = if token_type.eq_ignore_ascii_case("DPoP") {
            let key = signing_key.ok_or_else(|| {
                LarkError::DPoPBinding(
                    "token endpoint returned DPoP without a request proof".into(),
                )
            })?;
            Some(crate::dpop::DPoPBinding::new(
                resp.access_token.clone(),
                key,
            )?)
        } else {
            None
        };
        let ttl = Duration::from_secs(resp.expires_in.saturating_sub(EXPIRY_DELTA_SECONDS));
        let cached = CachedIssuedToken {
            access_token: resp.access_token.clone(),
            token_type: token_type.to_string(),
            dpop_jkt: dpop_binding
                .as_ref()
                .map(|binding| binding.key_thumbprint()),
        };
        if config.enable_token_cache && usable_token(&resp.access_token, rejected) {
            let cached = serde_json::to_string(&cached)?;
            if let Err(e) = self.cache.set(&token_key, &cached, ttl).await {
                tracing::warn!("client assertion tenant access token save cache: {e}");
            }
        }

        Ok(ClientAssertionTenantToken {
            access_token: resp.access_token,
            status_message: resp.status_message.filter(|message| !message.is_empty()),
            token_type: token_type.to_string(),
            dpop_binding,
        })
    }

    fn client_assertion_token_cache_key(
        config: &Config,
        grant_type: &str,
        tenant_key: &str,
        oauth_base_url: &str,
        aud: &str,
    ) -> String {
        if config.oauth_audience.is_some() {
            let scope =
                serde_json::json!([config.app_id, tenant_key, grant_type, oauth_base_url, aud]);
            return format!("{TENANT_ACCESS_TOKEN_KEY_PREFIX}:client_assertion_audience:{scope}");
        }
        if config.app_type == AppType::Marketplace {
            format!(
                "{TENANT_ACCESS_TOKEN_KEY_PREFIX}:client_assertion:{}:{tenant_key}:client_credentials:{oauth_base_url}",
                config.app_id
            )
        } else {
            format!(
                "{TENANT_ACCESS_TOKEN_KEY_PREFIX}:client_assertion:{}-{tenant_key}-{aud}",
                config.app_id
            )
        }
    }
}

fn dpop_option(config: &Config, url: &str) -> Result<(RequestOption, Option<DPoPKey>), LarkError> {
    let mut option = RequestOption::default();
    if config.dpop_mode == crate::dpop::DPoPMode::Disabled {
        return Ok((option, None));
    }
    let Some(key) = (match config.resolved_dpop_key() {
        Ok(key) => key,
        Err(err) if config.dpop_mode == crate::dpop::DPoPMode::Preferred => {
            tracing::warn!("DPoP key store unavailable, falling back to Bearer: {err}");
            return Ok((option, None));
        }
        Err(err) => return Err(err),
    }) else {
        return Ok((option, None));
    };
    let now = config.dpop_clock.now_unix_seconds()?;
    let proof = key.proof("POST", url, now)?;
    let mut headers = http::HeaderMap::new();
    headers.insert(
        "DPoP",
        http::HeaderValue::from_str(&proof).map_err(|e| LarkError::DPoPBinding(e.to_string()))?,
    );
    option.headers = Some(headers);
    Ok((option, Some(key)))
}

pub(crate) fn usable_token(token: &str, rejected: Option<&str>) -> bool {
    !token.trim().is_empty() && Some(token) != rejected
}

fn app_access_token_cache_key(app_id: &str, app_secret: &str) -> String {
    format!(
        "{APP_ACCESS_TOKEN_KEY_PREFIX}:app_secret:{app_id}:{}",
        app_secret_fingerprint(app_secret)
    )
}

fn tenant_access_token_cache_key(app_id: &str, app_secret: &str, tenant_key: &str) -> String {
    format!(
        "{TENANT_ACCESS_TOKEN_KEY_PREFIX}:app_secret:{app_id}:{}:{tenant_key}",
        app_secret_fingerprint(app_secret)
    )
}

fn app_secret_fingerprint(app_secret: &str) -> String {
    hex::encode(Sha256::digest(app_secret.as_bytes()))
}

pub struct AppTicketManager {
    cache: Arc<dyn Cache>,
}

impl std::fmt::Debug for AppTicketManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppTicketManager").finish_non_exhaustive()
    }
}

impl AppTicketManager {
    pub fn new(cache: Arc<dyn Cache>) -> Self {
        Self { cache }
    }

    pub async fn get(&self, config: &Config) -> Result<Option<String>, LarkError> {
        let key = format!("{APP_TICKET_KEY_PREFIX}-{}", config.app_id);
        let ticket = self.cache.get(&key).await?;

        if ticket.is_none() {
            self.apply_app_ticket(config).await?;
        }

        self.cache.get(&key).await
    }

    pub async fn set(&self, app_id: &str, value: &str, ttl: Duration) -> Result<(), LarkError> {
        let key = format!("{APP_TICKET_KEY_PREFIX}-{app_id}");
        self.cache.set(&key, value, ttl).await
    }

    pub(crate) async fn apply_app_ticket(&self, config: &Config) -> Result<(), LarkError> {
        let body = ResendAppTicketReq {
            app_id: &config.app_id,
            app_secret: &config.app_secret,
        };

        let mut api_req = ApiReq::new(http::Method::POST, APPLY_APP_TICKET_PATH);
        api_req.body = Some(ReqBody::json(&body)?);
        api_req.supported_access_token_types = vec![AccessTokenType::None];

        let option = RequestOption::default();
        transport::raw_send(config, &api_req, &option, None).await?;

        Ok(())
    }
}

#[derive(Serialize)]
struct SelfBuiltTokenReq<'a> {
    app_id: &'a str,
    app_secret: &'a str,
}

#[derive(Serialize)]
struct MarketplaceAppAccessTokenReq<'a> {
    app_id: &'a str,
    app_secret: &'a str,
    app_ticket: &'a str,
}

#[derive(Serialize)]
struct MarketplaceTenantAccessTokenReq<'a> {
    app_access_token: &'a str,
    tenant_key: &'a str,
}

#[derive(Deserialize)]
struct AppAccessTokenResp {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    msg: String,
    #[serde(default)]
    expire: u64,
    #[serde(default)]
    app_access_token: String,
}

#[derive(Deserialize)]
struct TenantAccessTokenResp {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    msg: String,
    #[serde(default)]
    expire: u64,
    #[serde(default)]
    tenant_access_token: String,
}

#[derive(Serialize)]
struct ResendAppTicketReq<'a> {
    app_id: &'a str,
    app_secret: &'a str,
}

#[derive(Serialize)]
struct OAuthTokenReq<'a> {
    grant_type: &'a str,
    client_assertion_type: &'a str,
    client_assertion: &'a str,
    client_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    tenant_key: Option<&'a str>,
}

#[derive(Deserialize)]
struct OAuthTokenResp {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    msg: String,
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_description: String,
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    expires_in: u64,
    #[serde(default)]
    #[allow(dead_code)]
    refresh_token: String,
    #[serde(default)]
    #[allow(dead_code)]
    refresh_token_expires_in: u64,
    #[serde(default)]
    #[allow(dead_code)]
    scope: String,
    #[serde(default)]
    status_message: Option<String>,
    #[serde(default)]
    data: Option<OAuthTokenErrorData>,
    #[serde(default)]
    #[allow(dead_code)]
    token_type: String,
}

#[derive(Serialize, Deserialize)]
struct CachedIssuedToken {
    access_token: String,
    token_type: String,
    #[serde(default)]
    dpop_jkt: Option<String>,
}

#[derive(Deserialize)]
struct OAuthTokenErrorData {
    challenge_url: Option<String>,
    cli_hint: Option<String>,
}

pub(crate) fn resolve_oauth_base_url(config: &Config) -> String {
    use crate::constants::{FEISHU_BASE_URL, FEISHU_OAUTH_BASE_URL, LARK_OAUTH_BASE_URL};

    if config.oauth_base_url != FEISHU_BASE_URL {
        return config.oauth_base_url.clone();
    }
    if config.base_url.contains("larksuite") {
        LARK_OAUTH_BASE_URL.to_string()
    } else {
        FEISHU_OAUTH_BASE_URL.to_string()
    }
}

pub(crate) fn extract_aud_from_url(url: &str) -> Result<String, LarkError> {
    let parsed = url::Url::parse(url)
        .map_err(|e| LarkError::ClientAssertion(format!("invalid oauth base url: {e}")))?;
    parsed
        .host_str()
        .map(|h| h.to_string())
        .ok_or_else(|| LarkError::ClientAssertion("oauth base url has no host".to_string()))
}

// ── Public token endpoint types (matching Go SDK) ──

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelfBuiltAppTokenReq {
    pub app_id: String,
    pub app_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplaceAppTokenReq {
    pub app_id: String,
    pub app_secret: String,
    pub app_ticket: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelfBuiltTenantTokenReq {
    pub app_id: String,
    pub app_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarketplaceTenantTokenReq {
    pub app_access_token: String,
    pub tenant_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResendAppTicketRequest {
    pub app_id: String,
    pub app_secret: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct AppTokenResponse {
    #[serde(default)]
    pub code: i64,
    #[serde(default)]
    pub msg: String,
    #[serde(default)]
    pub expire: u64,
    #[serde(default)]
    pub app_access_token: String,
}

impl AppTokenResponse {
    pub fn success(&self) -> bool {
        self.code == 0
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct TenantTokenResponse {
    #[serde(default)]
    pub code: i64,
    #[serde(default)]
    pub msg: String,
    #[serde(default)]
    pub expire: u64,
    #[serde(default)]
    pub tenant_access_token: String,
}

impl TenantTokenResponse {
    pub fn success(&self) -> bool {
        self.code == 0
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[non_exhaustive]
pub struct ResendAppTicketResponse {
    #[serde(default)]
    pub code: i64,
    #[serde(default)]
    pub msg: String,
}

impl ResendAppTicketResponse {
    pub fn success(&self) -> bool {
        self.code == 0
    }
}

pub(crate) async fn token_endpoint<Req: Serialize, Resp: for<'de> Deserialize<'de>>(
    config: &Config,
    path: &str,
    body: &Req,
) -> Result<(crate::resp::ApiResp, Resp), LarkError> {
    let mut api_req = ApiReq::new(http::Method::POST, path);
    api_req.body = Some(ReqBody::json(body)?);
    api_req.supported_access_token_types = vec![AccessTokenType::None];

    let option = RequestOption::default();
    let api_resp = transport::raw_send(config, &api_req, &option, None).await?;

    let resp: Resp = serde_json::from_slice(&api_resp.raw_body)?;
    Ok((api_resp, resp))
}

#[cfg(test)]
mod tests {
    use super::{app_access_token_cache_key, tenant_access_token_cache_key};

    #[test]
    fn app_secret_fingerprint_scopes_token_cache_keys_without_leaking_secret() {
        let app_key = app_access_token_cache_key("cli_a", "secret-a");
        let tenant_key = tenant_access_token_cache_key("cli_a", "secret-a", "tenant-key");

        assert_ne!(app_key, app_access_token_cache_key("cli_a", "secret-b"));
        assert_ne!(
            tenant_key,
            tenant_access_token_cache_key("cli_a", "secret-b", "tenant-key")
        );
        assert!(!app_key.contains("secret-a"));
        assert!(!tenant_key.contains("secret-a"));
    }
}
