//! OAuth app registration via device-code flow.
//!
//! Mirrors the Go SDK's `scene/registration` package. Drives the
//! `/oauth/v1/app/registration` endpoint to create a new app by
//! having the user scan a QR code.

use std::io::Write as _;
use std::time::Duration;

use base64::Engine as _;
use http::StatusCode;
use serde::{Deserialize, Serialize};
use tokio::time::{Instant, sleep, timeout_at};

use crate::constants::ERR_CODE_DEVICE_AUTHORIZATION_PENDING;
use crate::dpop::DPoPKey;
use crate::error::LarkError;

const SDK_NAME: &str = "rust-sdk";
const DEFAULT_FEISHU_DOMAIN: &str = "https://accounts.feishu.cn";
const DEFAULT_LARK_DOMAIN: &str = "https://accounts.larksuite.com";
const ENDPOINT: &str = "/oauth/v1/app/registration";
const DEFAULT_POLL_INTERVAL_SECS: u64 = 5;
const DEFAULT_EXPIRE_IN_SECS: u64 = 600;

pub const STATUS_POLLING: &str = "polling";
pub const STATUS_SLOW_DOWN: &str = "slow_down";
pub const STATUS_DOMAIN_SWITCHED: &str = "domain_switched";

#[derive(Debug, Clone)]
pub struct QRCodeInfo {
    pub url: String,
    pub expire_in: u64,
}

#[derive(Debug, Clone)]
pub struct StatusChangeInfo {
    pub status: String,
    pub interval: u64,
}

#[derive(Debug, Clone, Default)]
pub struct AppPreset {
    pub avatar: Vec<String>,
    pub name: String,
    pub desc: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AppAddons {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<bool>,
    #[serde(default, skip_serializing_if = "AppAddonsScopes::is_empty")]
    pub scopes: AppAddonsScopes,
    #[serde(default, skip_serializing_if = "AppAddonsEvents::is_empty")]
    pub events: AppAddonsEvents,
    #[serde(default, skip_serializing_if = "AppAddonsCallbacks::is_empty")]
    pub callbacks: AppAddonsCallbacks,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AppAddonsScopes {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tenant: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user: Vec<String>,
}

impl AppAddonsScopes {
    fn is_empty(&self) -> bool {
        self.tenant.is_empty() && self.user.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AppAddonsEvents {
    #[serde(default, skip_serializing_if = "AppAddonsEventItems::is_empty")]
    pub items: AppAddonsEventItems,
}

impl AppAddonsEvents {
    fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AppAddonsEventItems {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tenant: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user: Vec<String>,
}

impl AppAddonsEventItems {
    fn is_empty(&self) -> bool {
        self.tenant.is_empty() && self.user.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AppAddonsCallbacks {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
}

impl AppAddonsCallbacks {
    fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct UserInfo {
    pub open_id: String,
    pub tenant_brand: String,
}

#[derive(Debug, Clone)]
pub struct RegisterAppResult {
    pub client_id: String,
    pub client_secret: String,
    pub user_info: Option<UserInfo>,
}

pub type OnQRCode = Box<dyn Fn(&QRCodeInfo) + Send + Sync>;
pub type OnStatusChange = Box<dyn Fn(&StatusChangeInfo) + Send + Sync>;

pub struct Options {
    pub source: String,
    pub domain: String,
    pub lark_domain: String,
    pub app_preset: Option<AppPreset>,
    pub addons: Option<AppAddons>,
    pub create_only: bool,
    pub app_id: String,
    pub on_qr_code: OnQRCode,
    pub on_status_change: Option<OnStatusChange>,
}

#[derive(Debug, Clone)]
pub struct RegisterAppError {
    pub code: String,
    pub description: String,
}

impl std::fmt::Display for RegisterAppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "register app error: {}: {}", self.code, self.description)
    }
}

impl std::error::Error for RegisterAppError {}

/// Reason for [LarkError::RegistrationFailed]. No server text or credentials are retained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RegistrationFailure {
    /// The user or platform explicitly denied authorization.
    Denied,
    /// The server expired the device grant or the local polling deadline elapsed.
    Expired,
    /// The HTTP, platform or OAuth response did not authorize this operation.
    Rejected,
    /// The server returned malformed or unusable registration data.
    InvalidResponse,
    /// The credentials identify a different platform from the issuing endpoint.
    BrandMismatch,
}

#[derive(Deserialize)]
struct BeginResponse {
    device_code: String,
    verification_uri_complete: String,
    #[serde(default)]
    interval: u64,
    expire_in: Option<i64>,
    expires_in: Option<i64>,
}

impl BeginResponse {
    fn lifetime(&self) -> u64 {
        [self.expire_in, self.expires_in]
            .into_iter()
            .flatten()
            .find(|&n| n > 0)
            .and_then(|n| u64::try_from(n).ok())
            .unwrap_or(DEFAULT_EXPIRE_IN_SECS)
    }
}

#[derive(Deserialize)]
struct PollResponse {
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    client_secret: String,
    #[serde(default)]
    user_info: Option<PollUserInfo>,
}

#[derive(Deserialize)]
struct PollUserInfo {
    #[serde(default)]
    open_id: String,
    #[serde(default)]
    tenant_brand: String,
}

fn normalize_interval(interval: u64) -> u64 {
    if interval == 0 {
        DEFAULT_POLL_INTERVAL_SECS
    } else {
        interval
    }
}

// Decode the envelope before the credentials. Invalid success fields must
// never obscure a rejection or cause its message to appear in diagnostics.
#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    code: i64,
    error: Option<serde_json::Value>,
    log_id: Option<serde_json::Value>,
}

struct RegistrationReply {
    status: StatusCode,
    code: Option<i64>,
    log_id: Option<String>,
    body: bytes::Bytes,
}

enum PollDisposition {
    Ready,
    Pending,
    SlowDown,
}

impl RegistrationReply {
    fn failure(&self, reason: RegistrationFailure) -> LarkError {
        LarkError::RegistrationFailed {
            reason,
            status: Some(self.status.as_u16()),
            code: self.code,
            log_id: self.log_id.clone(),
        }
    }

    fn decode<T: serde::de::DeserializeOwned>(&self) -> Result<T, LarkError> {
        serde_json::from_slice(&self.body)
            .map_err(|_| self.failure(RegistrationFailure::InvalidResponse))
    }

    fn check(&mut self, polling: bool) -> Result<PollDisposition, LarkError> {
        // Serde also accepts positional arrays for structs. Accounts requires an object.
        let malformed = || {
            self.failure(if self.status.is_success() {
                RegistrationFailure::InvalidResponse
            } else {
                RegistrationFailure::Rejected
            })
        };
        if !self.body.trim_ascii_start().starts_with(b"{") {
            return Err(malformed());
        }
        let envelope: Envelope = serde_json::from_slice(&self.body).map_err(|_| malformed())?;
        let error = envelope.error.as_ref();
        self.code = (envelope.code != 0).then_some(envelope.code);
        if self.log_id.is_none() {
            self.log_id = [
                envelope.log_id.as_ref(),
                error.and_then(|e| e.get("log_id")),
            ]
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str())
            .find(|id| !id.trim().is_empty())
            .map(str::to_owned);
        }
        let oauth = match error {
            None => "",
            Some(serde_json::Value::String(value)) => value.as_str(),
            Some(_) => return Err(self.failure(RegistrationFailure::Rejected)),
        };
        // Accounts can report pending and slow_down as HTTP 400 with code
        // 20094. Never allow either hint to override an unrelated denial.
        if polling
            && (self.status.is_success() || self.status == StatusCode::BAD_REQUEST)
            && matches!(
                self.code,
                None | Some(ERR_CODE_DEVICE_AUTHORIZATION_PENDING)
            )
        {
            match oauth {
                "authorization_pending" => return Ok(PollDisposition::Pending),
                "slow_down" => return Ok(PollDisposition::SlowDown),
                _ => {}
            }
        }
        match oauth {
            "" if self.status.is_success() && self.code.is_none() => Ok(PollDisposition::Ready),
            "access_denied" => Err(self.failure(RegistrationFailure::Denied)),
            "expired_token" | "invalid_grant" => Err(self.failure(RegistrationFailure::Expired)),
            _ => Err(self.failure(RegistrationFailure::Rejected)),
        }
    }
}

fn registration_expired() -> LarkError {
    LarkError::RegistrationFailed {
        reason: RegistrationFailure::Expired,
        status: None,
        code: None,
        log_id: None,
    }
}

fn build_endpoint_url(domain: &str) -> String {
    format!("{}{ENDPOINT}", domain.trim_end_matches('/'))
}

fn validate_addons_list(values: &[String], path: &str) -> Result<usize, LarkError> {
    for (idx, value) in values.iter().enumerate() {
        if value.is_empty() {
            return Err(LarkError::Registration(format!(
                "registration: {path}[{idx}] must be a non-empty string"
            )));
        }
    }
    Ok(values.len())
}

fn encode_addons(addons: &AppAddons) -> Result<String, LarkError> {
    let mut count = 0usize;
    count += validate_addons_list(&addons.scopes.tenant, "Addons.Scopes.Tenant")?;
    count += validate_addons_list(&addons.scopes.user, "Addons.Scopes.User")?;
    count += validate_addons_list(&addons.events.items.tenant, "Addons.Events.Items.Tenant")?;
    count += validate_addons_list(&addons.events.items.user, "Addons.Events.Items.User")?;
    count += validate_addons_list(&addons.callbacks.items, "Addons.Callbacks.Items")?;
    if count == 0 && addons.preset != Some(false) {
        return Err(LarkError::Registration(
            "registration: Addons must contain at least one scope, event or callback".into(),
        ));
    }

    let body = serde_json::to_vec(addons).map_err(|e| {
        LarkError::Registration(format!("registration: marshal Addons failed: {e}"))
    })?;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all(&body)
        .map_err(|e| LarkError::Registration(format!("registration: gzip Addons failed: {e}")))?;
    let compressed = encoder
        .finish()
        .map_err(|e| LarkError::Registration(format!("registration: gzip Addons failed: {e}")))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(compressed))
}

fn app_preset_pairs(preset: &AppPreset) -> Result<Vec<(String, String)>, LarkError> {
    if preset.avatar.len() > 6 {
        return Err(LarkError::Registration(format!(
            "registration: AppPreset.Avatar supports at most 6 URLs, got {}",
            preset.avatar.len()
        )));
    }
    let mut pairs = Vec::new();
    for (idx, avatar) in preset.avatar.iter().enumerate() {
        if avatar.is_empty() {
            return Err(LarkError::Registration(format!(
                "registration: AppPreset.Avatar[{idx}] must be a non-empty string"
            )));
        }
        pairs.push(("avatar".to_string(), avatar.clone()));
    }
    if !preset.name.is_empty() {
        pairs.push(("name".to_string(), preset.name.clone()));
    }
    if !preset.desc.is_empty() {
        pairs.push(("desc".to_string(), preset.desc.clone()));
    }
    Ok(pairs)
}

fn build_qr_code_url(raw_url: &str, opts: &Options) -> Result<String, LarkError> {
    let mut parsed = url::Url::parse(raw_url)
        .map_err(|e| LarkError::Registration(format!("invalid QR URL: {e}")))?;
    {
        let preserved: Vec<(String, String)> = parsed.query_pairs().into_owned().collect();
        let mut q = parsed.query_pairs_mut();
        q.clear();
        for (key, value) in preserved {
            if key != "from" && key != "tp" && key != "source" {
                q.append_pair(&key, &value);
            }
        }
        q.append_pair("from", "sdk");
        q.append_pair("tp", "sdk");
        if opts.source.is_empty() {
            q.append_pair("source", SDK_NAME);
        } else {
            q.append_pair("source", &format!("{SDK_NAME}/{}", opts.source));
        }
        if let Some(ref preset) = opts.app_preset {
            for (key, value) in app_preset_pairs(preset)? {
                q.append_pair(&key, &value);
            }
        }
        if let Some(ref addons) = opts.addons {
            q.append_pair("addons", &encode_addons(addons)?);
        }
        if opts.create_only {
            q.append_pair("createOnly", "true");
        }
        if !opts.app_id.is_empty() {
            if opts.app_id.trim().is_empty() {
                return Err(LarkError::Registration(
                    "registration: Options.AppID must be a non-empty string".into(),
                ));
            }
            q.append_pair("clientID", &opts.app_id);
        }
    }
    Ok(parsed.to_string())
}

async fn do_registration_request_with_dpop(
    client: &aioduct::TokioClient,
    domain: &str,
    form: &[(&str, &str)],
    dpop: Option<&DPoPKey>,
    resolver: Option<&std::sync::Arc<dyn crate::PlatformUrlResolver>>,
) -> Result<RegistrationReply, LarkError> {
    let url = crate::url_resolver::resolve(resolver, &build_endpoint_url(domain))?;
    let body: String = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(form)
        .finish();
    let mut request = client
        .request(http::Method::POST, &url)
        .map_err(|e| LarkError::Registration(format!("invalid registration url: {e}")))?
        .header(
            http::header::CONTENT_TYPE,
            http::HeaderValue::from_static("application/x-www-form-urlencoded"),
        )
        .body(body.into_bytes());
    if let Some(key) = dpop {
        let proof = key
            .proof("POST", &url, chrono_like_now())
            .map_err(|e| LarkError::Registration(format!("DPoP proof failed: {e}")))?;
        request = request.header(
            http::header::HeaderName::from_static("dpop"),
            http::HeaderValue::from_str(&proof)
                .map_err(|e| LarkError::Registration(format!("invalid DPoP proof header: {e}")))?,
        );
    }
    let resp = request.send().await.map_err(|e| {
        LarkError::Registration(format!(
            "registration request failed at {}: {}",
            crate::url_resolver::diagnostic_url(&url),
            e.into_error()
        ))
    })?;
    if resolver.is_some() && resp.status().is_redirection() {
        return Err(LarkError::Registration(
            "registration redirect refused".into(),
        ));
    }
    let status = resp.status();
    let log_id = crate::resp::diagnostic_header_id(resp.headers()).map(str::to_owned);
    let body = resp
        .bytes()
        .await
        .map_err(|_| LarkError::RegistrationFailed {
            reason: RegistrationFailure::InvalidResponse,
            status: Some(status.as_u16()),
            code: None,
            log_id: log_id.clone(),
        })?;
    Ok(RegistrationReply {
        status,
        code: None,
        log_id,
        body,
    })
}

fn chrono_like_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

/// Begin app registration and poll for a client ID and secret.
///
/// The QR callback receives the lifetime in seconds. One deadline covers
/// all polls, including waits and a possible switch to Lark. Terminal
/// replies return [LarkError::RegistrationFailed] without further polling.
pub async fn register_app(opts: Options) -> Result<RegisterAppResult, LarkError> {
    register_app_with_dpop(opts, None).await
}

/// Run [register_app] with an optional DPoP key for each poll.
pub async fn register_app_with_dpop(
    opts: Options,
    dpop_key: Option<DPoPKey>,
) -> Result<RegisterAppResult, LarkError> {
    register_app_with_url_resolver(opts, dpop_key, None).await
}

/// Register through an optional trusted platform URL resolver.
///
/// Resolves both begin and poll requests (including domain switches) before
/// DPoP signing. Server-returned verification links remain unchanged.
/// With a resolver configured, registration requests reject redirects to avoid
/// replaying proofs or device-code forms to another endpoint.
pub async fn register_app_with_url_resolver(
    opts: Options,
    dpop_key: Option<DPoPKey>,
    resolver: Option<std::sync::Arc<dyn crate::PlatformUrlResolver>>,
) -> Result<RegisterAppResult, LarkError> {
    let domain = if opts.domain.is_empty() {
        DEFAULT_FEISHU_DOMAIN.to_string()
    } else {
        opts.domain.clone()
    };
    let lark_domain = if opts.lark_domain.is_empty() {
        DEFAULT_LARK_DOMAIN.to_string()
    } else {
        opts.lark_domain.clone()
    };

    let client = {
        crate::config::install_default_crypto_provider();
        aioduct::TokioClient::builder()
            .system_proxy()
            .tls(aioduct::tls::RustlsConnector::with_webpki_roots())
            .redirect_policy(if resolver.is_some() {
                aioduct::RedirectPolicy::none()
            } else {
                aioduct::RedirectPolicy::default()
            })
            .timeout(std::time::Duration::from_secs(30))
            .build()?
    };

    let mut reply = do_registration_request_with_dpop(
        &client,
        &domain,
        &[
            ("action", "begin"),
            ("archetype", "PersonalAgent"),
            ("auth_method", "client_secret"),
            ("request_user_info", "open_id"),
        ],
        None,
        resolver.as_ref(),
    )
    .await?;

    reply.check(false)?;
    let begin: BeginResponse = reply.decode()?;
    if begin.device_code.trim().is_empty() || begin.verification_uri_complete.trim().is_empty() {
        return Err(reply.failure(RegistrationFailure::InvalidResponse));
    }

    let expire_in = begin.lifetime();
    let deadline = Instant::now()
        .checked_add(Duration::from_secs(expire_in))
        .ok_or_else(|| reply.failure(RegistrationFailure::InvalidResponse))?;
    drop(reply);
    let qr_url = build_qr_code_url(&begin.verification_uri_complete, &opts)?;
    (opts.on_qr_code)(&QRCodeInfo {
        url: qr_url,
        expire_in,
    });

    let poll_form = [
        ("action", "poll"),
        ("device_code", begin.device_code.as_str()),
    ];
    let mut current_domain = domain.as_str();
    let mut interval = normalize_interval(begin.interval);
    let mut switched_domain = false;
    let mut wait_before_poll = false;

    loop {
        if wait_before_poll {
            let remaining = deadline.saturating_duration_since(Instant::now());
            sleep(Duration::from_secs(interval).min(remaining)).await;
        }
        if Instant::now() >= deadline {
            return Err(registration_expired());
        }
        wait_before_poll = true;

        let request = do_registration_request_with_dpop(
            &client,
            current_domain,
            &poll_form,
            dpop_key.as_ref(),
            resolver.as_ref(),
        );
        let mut reply = timeout_at(deadline, request)
            .await
            .map_err(|_| registration_expired())??;
        if Instant::now() >= deadline {
            return Err(registration_expired());
        }
        let disposition = reply.check(true)?;
        let resp: PollResponse = reply.decode()?;

        let brand = resp
            .user_info
            .as_ref()
            .map(|ui| ui.tenant_brand.trim())
            .unwrap_or_default();
        if !switched_domain && brand.eq_ignore_ascii_case("lark") {
            current_domain = &lark_domain;
            switched_domain = true;
            if let Some(ref cb) = opts.on_status_change {
                cb(&StatusChangeInfo {
                    status: STATUS_DOMAIN_SWITCHED.into(),
                    interval,
                });
            }
            wait_before_poll = false;
            continue;
        }

        let status = match disposition {
            PollDisposition::Pending => STATUS_POLLING,
            PollDisposition::SlowDown => {
                interval = interval.saturating_add(5);
                STATUS_SLOW_DOWN
            }
            PollDisposition::Ready => {
                if resp.client_id.trim().is_empty() || resp.client_secret.trim().is_empty() {
                    continue;
                }
                let expected = if switched_domain { "lark" } else { "feishu" };
                if !brand.is_empty() && !brand.eq_ignore_ascii_case(expected) {
                    return Err(reply.failure(RegistrationFailure::BrandMismatch));
                }
                return Ok(RegisterAppResult {
                    client_id: resp.client_id,
                    client_secret: resp.client_secret,
                    user_info: resp.user_info.map(|ui| UserInfo {
                        open_id: ui.open_id,
                        tenant_brand: ui.tenant_brand,
                    }),
                });
            }
        };
        if let Some(ref cb) = opts.on_status_change {
            cb(&StatusChangeInfo {
                status: status.into(),
                interval,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn registration_failure_preserves_distinct_reasons() {
        fn check_value<T: Clone + Eq + std::fmt::Debug>(original: T, other: T) {
            assert_eq!(original.clone(), original);
            assert_ne!(original, other);
        }
        check_value(RegistrationFailure::Denied, RegistrationFailure::Expired);
    }

    async fn mock_server_with_requests(
        responses: Vec<String>,
    ) -> (
        std::net::SocketAddr,
        tokio::task::JoinHandle<()>,
        Arc<Mutex<Vec<String>>>,
    ) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let responses = Arc::new(responses);
        let counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));

        let handle = tokio::spawn({
            let requests = Arc::clone(&requests);
            async move {
                loop {
                    let Ok((mut stream, _)) = listener.accept().await else {
                        break;
                    };
                    let responses = Arc::clone(&responses);
                    let counter = Arc::clone(&counter);
                    let requests = Arc::clone(&requests);
                    tokio::spawn(async move {
                        use tokio::io::{AsyncReadExt, AsyncWriteExt};

                        let mut buf = vec![0u8; 8192];
                        let Ok(n) = stream.read(&mut buf).await else {
                            return;
                        };
                        requests
                            .lock()
                            .unwrap()
                            .push(String::from_utf8_lossy(&buf[..n]).to_string());
                        let idx = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        let resp_idx = idx.min(responses.len() - 1);
                        let _ = stream.write_all(responses[resp_idx].as_bytes()).await;
                        let _ = stream.shutdown().await;
                    });
                }
            }
        });

        (addr, handle, requests)
    }

    #[test]
    fn qr_url_preserves_unrelated_query_params() {
        let opts = Options {
            source: "local-test".to_string(),
            domain: String::new(),
            lark_domain: String::new(),
            app_preset: None,
            addons: None,
            create_only: false,
            app_id: String::new(),
            on_qr_code: Box::new(|_| {}),
            on_status_change: None,
        };
        let url = build_qr_code_url(
            "https://qr.example.com/scan?foo=bar&from=old&tp=old&source=other",
            &opts,
        )
        .unwrap();
        let parsed = url::Url::parse(&url).unwrap();
        let mut query = parsed.query_pairs();
        assert!(query.clone().any(|(k, v)| k == "foo" && v == "bar"));
        assert!(query.clone().any(|(k, v)| k == "from" && v == "sdk"));
        assert!(query.clone().any(|(k, v)| k == "tp" && v == "sdk"));
        assert!(query.any(|(k, v)| k == "source" && v == "rust-sdk/local-test"));
    }

    #[test]
    fn qr_url_adds_preset_addons_create_only_and_app_id() {
        let opts = Options {
            source: String::new(),
            domain: String::new(),
            lark_domain: String::new(),
            app_preset: Some(AppPreset {
                avatar: vec!["https://example.com/a.png".into()],
                name: "Bot {user}".into(),
                desc: "Desc {user}".into(),
            }),
            addons: Some(AppAddons {
                preset: None,
                scopes: AppAddonsScopes {
                    tenant: vec!["im:message:send_as_bot".into()],
                    user: vec!["calendar:calendar:read".into()],
                },
                events: AppAddonsEvents {
                    items: AppAddonsEventItems {
                        tenant: vec!["im.message.receive_v1".into()],
                        user: Vec::new(),
                    },
                },
                callbacks: AppAddonsCallbacks {
                    items: vec!["card.action.trigger".into()],
                },
            }),
            create_only: true,
            app_id: "cli_existing".into(),
            on_qr_code: Box::new(|_| {}),
            on_status_change: None,
        };

        let url = build_qr_code_url("https://qr.example.com/scan", &opts).unwrap();
        let parsed = url::Url::parse(&url).unwrap();
        let pairs: std::collections::HashMap<_, _> = parsed.query_pairs().into_owned().collect();
        assert_eq!(pairs.get("source").map(String::as_str), Some("rust-sdk"));
        assert_eq!(
            pairs.get("avatar").map(String::as_str),
            Some("https://example.com/a.png")
        );
        assert_eq!(pairs.get("name").map(String::as_str), Some("Bot {user}"));
        assert_eq!(pairs.get("desc").map(String::as_str), Some("Desc {user}"));
        assert_eq!(pairs.get("createOnly").map(String::as_str), Some("true"));
        assert_eq!(
            pairs.get("clientID").map(String::as_str),
            Some("cli_existing")
        );

        let addons = pairs.get("addons").unwrap();
        let compressed = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(addons)
            .unwrap();
        let mut decoder = flate2::read::GzDecoder::new(compressed.as_slice());
        let mut decoded = String::new();
        std::io::Read::read_to_string(&mut decoder, &mut decoded).unwrap();
        let json: crate::JsonValue = serde_json::from_str(&decoded).unwrap();
        assert_eq!(json["scopes"]["tenant"][0], "im:message:send_as_bot");
        assert_eq!(
            json["events"]["items"]["tenant"][0],
            "im.message.receive_v1"
        );
        assert_eq!(json["callbacks"]["items"][0], "card.action.trigger");
        assert!(json.get("preset").is_none());
    }

    #[test]
    fn addons_preset_false_serializes_and_allows_empty_addons() {
        let encoded = encode_addons(&AppAddons {
            preset: Some(false),
            ..Default::default()
        })
        .unwrap();
        let compressed = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(encoded)
            .unwrap();
        let mut decoder = flate2::read::GzDecoder::new(compressed.as_slice());
        let mut decoded = String::new();
        std::io::Read::read_to_string(&mut decoder, &mut decoded).unwrap();

        let json: crate::JsonValue = serde_json::from_str(&decoded).unwrap();
        assert_eq!(json, serde_json::json!({ "preset": false }).into());
    }

    #[test]
    fn addons_preset_true_or_unset_requires_entries() {
        for preset in [None, Some(true)] {
            let err = encode_addons(&AppAddons {
                preset,
                ..Default::default()
            })
            .unwrap_err();
            assert!(
                err.to_string()
                    .contains("Addons must contain at least one scope, event or callback")
            );
        }
    }

    #[test]
    fn addons_preset_false_keeps_non_empty_string_validation() {
        let err = encode_addons(&AppAddons {
            preset: Some(false),
            callbacks: AppAddonsCallbacks {
                items: vec!["card.action.trigger".into(), String::new()],
            },
            ..Default::default()
        })
        .unwrap_err();
        assert!(
            err.to_string()
                .contains("Addons.Callbacks.Items[1] must be a non-empty string")
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn register_app_keeps_polling_on_empty_response() {
        let page1 = r#"{"device_code":"device-empty","verification_uri_complete":"https://qr.example.com/scan?foo=bar&from=old&tp=old&source=other","interval":1,"expire_in":60}"#;
        let page2 = r#"{}"#;
        let page3 = r#"{"client_id":"cli_after_empty","client_secret":"sec_after_empty"}"#;
        let (addr, _h, requests) = mock_server_with_requests(vec![
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                page1.len(),
                page1
            ),
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                page2.len(),
                page2
            ),
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                page3.len(),
                page3
            ),
        ])
        .await;

        let qr_info = Arc::new(Mutex::new(None));
        let qr_info_cb = Arc::clone(&qr_info);
        let statuses = Arc::new(Mutex::new(Vec::new()));
        let statuses_cb = Arc::clone(&statuses);
        let handle = tokio::spawn(register_app(Options {
            source: "local".to_string(),
            domain: format!("http://{}", addr),
            lark_domain: String::new(),
            app_preset: None,
            addons: None,
            create_only: false,
            app_id: String::new(),
            on_qr_code: Box::new(move |info| {
                *qr_info_cb.lock().unwrap() = Some(info.clone());
            }),
            on_status_change: Some(Box::new(move |info| {
                statuses_cb.lock().unwrap().push(info.status.clone());
            })),
        }));

        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                if requests.lock().unwrap().len() >= 3 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("registration should complete the begin and two poll requests");
        assert_eq!(requests.lock().unwrap().len(), 3);

        let result = handle.await.unwrap().unwrap();
        assert_eq!(result.client_id, "cli_after_empty");
        assert_eq!(statuses.lock().unwrap().as_slice(), &[] as &[String]);

        let qr_info = qr_info.lock().unwrap().clone().unwrap();
        let parsed = url::Url::parse(&qr_info.url).unwrap();
        let mut query = parsed.query_pairs();
        assert!(query.clone().any(|(k, v)| k == "foo" && v == "bar"));
        assert!(query.clone().any(|(k, v)| k == "from" && v == "sdk"));
        assert!(query.clone().any(|(k, v)| k == "tp" && v == "sdk"));
        assert!(query.any(|(k, v)| k == "source" && v == "rust-sdk/local"));
    }
}
