use std::time::{Duration, UNIX_EPOCH};

use http::{StatusCode, header};
use serde::Deserialize;
use tokio::time::Instant;

use super::{
    AccessToken, AccessTokenRespData, DeviceAuthorization, DeviceAuthorizationResponse,
    OAuthTokenRequestBody,
};
use crate::constants::{DEVICE_AUTHORIZATION_URL_PATH, OAUTH_TOKEN_URL_PATH, USER_AGENT};
use crate::dpop::{DPoPBinding, DPoPClock, DPoPError, DPoPKey, OffsetDPoPClock};
use crate::error::{
    BodyFailure, LarkError, OAuthRejection, ResponseFieldFailure, TimeoutPhase, TransportError,
};
use crate::resp::{ApiResp, CodeError, diagnostic_header_id};

mod bearer;
pub use bearer::BearerTokenResp;

const HEARTBEAT_PATH: &str = "/accounts/status/heartbeat";
const CLOCK_SYNC_TIMEOUT: Duration = Duration::from_secs(5);
const ACCOUNTS_BODY_LIMIT: usize = 1024 * 1024;
const CLOCK_SKEW_CODE: i64 = 20153;
const INVALID_DPOP_PROOF: &str = "invalid_dpop_proof";
pub(super) const DEFAULT_DEVICE_POLL_INTERVAL: u64 = 5;

/// A user token issued by Accounts and bound to the device poller's DPoP key.
#[non_exhaustive]
pub struct DPoPDeviceTokenResp {
    pub data: AccessTokenRespData,
    pub binding: DPoPBinding,
    /// Optional advisory supplied by Accounts alongside the successful token.
    pub status_message: Option<String>,
}

impl std::fmt::Debug for DPoPDeviceTokenResp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DPoPDeviceTokenResp")
            .field("binding", &self.binding)
            .finish_non_exhaustive()
    }
}

/// A refreshed user token and its binding to the original DPoP key.
#[non_exhaustive]
pub struct DPoPRefreshResp {
    /// Token data returned by Accounts. Keep the previous refresh token if
    /// `refresh_token` is absent.
    pub data: AccessTokenRespData,
    pub binding: DPoPBinding,
    /// Optional advisory supplied by Accounts alongside the successful token.
    pub status_message: Option<String>,
}

impl std::fmt::Debug for DPoPRefreshResp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DPoPRefreshResp")
            .field("binding", &self.binding)
            .finish_non_exhaustive()
    }
}

impl AccessToken<'_> {
    /// Request a device code from the Accounts deployment used for DPoP token grants.
    ///
    /// Present the verification link to the user, then call
    /// [`Self::poll_device_token_dpop`] using the same client.
    pub async fn request_device_authorization_dpop(
        &self,
        scope: Option<&str>,
    ) -> Result<DeviceAuthorization, LarkError> {
        self.request_accounts_device(scope).await
    }

    async fn request_accounts_device(
        &self,
        scope: Option<&str>,
    ) -> Result<DeviceAuthorization, LarkError> {
        let basic_auth = self.device_authorization_basic_auth()?;
        let mut fields = vec![("client_id", self.config.app_id.as_str())];
        if let Some(scope) = scope.filter(|scope| !scope.is_empty()) {
            fields.push(("scope", scope));
        }
        let endpoint = self.accounts_url(DEVICE_AUTHORIZATION_URL_PATH)?;
        let response = self
            .accounts_post(
                &endpoint,
                AccountsPost::DeviceAuthorization {
                    basic_auth: &basic_auth,
                    fields: &fields,
                },
                self.config.req_timeout,
            )
            .await?;
        DeviceAuthorizationResponse::decode(&response)
    }

    /// Poll Accounts for a DPoP-bound user token after requesting a device code.
    ///
    /// Start the flow with [`Self::request_device_authorization_dpop`].
    /// Supply a key and a clock scoped to the trusted Accounts destination.
    /// Keep the key to sign resource requests and to refresh this credential.
    /// A Bearer response or an ambiguous transport failure ends polling.
    pub async fn poll_device_token_dpop(
        &self,
        device: &DeviceAuthorization,
        key: &DPoPKey,
        clock: &OffsetDPoPClock,
    ) -> Result<DPoPDeviceTokenResp, LarkError> {
        let mut poll = DevicePoll::new(device)?;
        let grant = self.device_grant(device)?;
        let endpoint = self.accounts_url(OAUTH_TOKEN_URL_PATH)?;
        let mut clock_recovery_used = false;
        loop {
            let remaining = poll.wait().await?;
            let (response, mut token) = self
                .send_dpop_grant(
                    &endpoint,
                    grant,
                    key,
                    clock,
                    self.config.req_timeout.min(remaining),
                )
                .await?;
            if !clock_recovery_used
                && token.is_clock_rejection()
                && adjust_from_date(clock, &response.header)
            {
                clock_recovery_used = true;
                continue;
            }

            if matches!(response.status_code, 200 | 400) && token.has_no_tokens() {
                match token.error.as_str() {
                    "authorization_pending" => continue,
                    "slow_down" => {
                        poll.slow_down();
                        continue;
                    }
                    _ => {}
                }
            }
            let binding = token.bind(&response, key, grant.operation())?;
            return Ok(DPoPDeviceTokenResp {
                data: token.data,
                binding,
                status_message: token.status_message,
            });
        }
    }

    /// Refresh an existing DPoP-bound user token through Accounts OAuth.
    ///
    /// Supply the original signing key and a clock scoped to the trusted
    /// Accounts destination. Serialize refreshes for each credential and
    /// persist the returned tokens together with the same key identity.
    /// The SDK signs a fresh proof for each send and retries once only after
    /// an explicit proof rejection with an acceptable server timestamp.
    pub async fn refresh_dpop(
        &self,
        refresh_token: &str,
        key: &DPoPKey,
        clock: &OffsetDPoPClock,
    ) -> Result<DPoPRefreshResp, LarkError> {
        let grant = self.refresh_grant(refresh_token)?;
        let endpoint = self.accounts_url(OAUTH_TOKEN_URL_PATH)?;

        let grant = AccountsGrant::Refresh(&grant);
        let send = || self.send_dpop_grant(&endpoint, grant, key, clock, self.config.req_timeout);
        let (response, token) = send().await?;
        let (response, mut token) =
            if token.is_clock_rejection() && adjust_from_date(clock, &response.header) {
                send().await?
            } else {
                (response, token)
            };
        let binding = token.bind(&response, key, grant.operation())?;
        Ok(DPoPRefreshResp {
            data: token.data,
            binding,
            status_message: token.status_message,
        })
    }

    /// Calibrate a proof clock with the configured Accounts heartbeat.
    ///
    /// The POST carries no credentials and has a deadline of at most five
    /// seconds. The clock keeps its prior offset if calibration fails.
    pub async fn sync_dpop_clock(&self, clock: &OffsetDPoPClock) -> Result<(), LarkError> {
        let endpoint = self.accounts_url(HEARTBEAT_PATH)?;
        let timeout = self.config.req_timeout.min(CLOCK_SYNC_TIMEOUT);
        let response = self
            .accounts_post(&endpoint, AccountsPost::Heartbeat, timeout)
            .await?;
        if response.status_code != StatusCode::OK.as_u16() {
            return Err(grant_rejection(&response, "Accounts heartbeat"));
        }

        let heartbeat: HeartbeatResponse = decode_grant(&response, "Accounts heartbeat")?;
        if heartbeat.code != 0 {
            return Err(grant_rejection(&response, "Accounts heartbeat"));
        }
        let server_time = heartbeat
            .data
            .and_then(|data| data.now.parse::<i64>().ok())
            .filter(|&timestamp| timestamp > 0)
            .ok_or_else(|| response.invalid_field("data.now", ResponseFieldFailure::Invalid))?;
        clock.adjust_to_server_time(server_time)?;
        Ok(())
    }

    fn device_grant<'a>(
        &'a self,
        device: &'a DeviceAuthorization,
    ) -> Result<AccountsGrant<'a>, LarkError> {
        Ok(AccountsGrant::Device([
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", &device.device_code),
            ("client_id", &self.config.app_id),
            ("client_secret", self.require_app_secret()?),
        ]))
    }

    fn refresh_grant(&self, refresh_token: &str) -> Result<OAuthTokenRequestBody, LarkError> {
        if refresh_token.trim().is_empty() {
            return Err(LarkError::missing(
                "refresh_token",
                "refresh token is empty",
            ));
        }
        Ok(OAuthTokenRequestBody {
            grant_type: "refresh_token".into(),
            client_id: Some(self.config.app_id.clone()),
            client_secret: Some(self.require_app_secret()?.into()),
            refresh_token: Some(refresh_token.into()),
            ..Default::default()
        })
    }

    fn accounts_url(&self, path: &str) -> Result<String, LarkError> {
        let base_url = crate::token::resolve_oauth_base_url(self.config);
        let base = url::Url::parse(&base_url)
            .ok()
            .filter(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.host_str().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none()
            })
            .ok_or_else(|| {
                LarkError::invalid("oauth_base_url", "invalid Accounts OAuth base URL")
            })?;
        let logical_url = format!("{}{path}", base.as_str().trim_end_matches('/'));
        crate::url_resolver::resolve(self.config.platform_url_resolver.as_ref(), &logical_url)
    }

    async fn send_dpop_grant(
        &self,
        endpoint: &str,
        grant: AccountsGrant<'_>,
        key: &DPoPKey,
        clock: &OffsetDPoPClock,
        timeout: Duration,
    ) -> Result<(ApiResp, AccountsTokenResponse), LarkError> {
        let proof = key.proof("POST", endpoint, clock.now_unix_seconds()?)?;
        let response = self
            .accounts_post(endpoint, AccountsPost::Grant(grant, Some(&proof)), timeout)
            .await?;
        let status = response.status_code;
        if !matches!(status, 200 | 400 | 401 | 403) {
            return Err(grant_rejection(&response, grant.operation()));
        }
        let token = decode_grant(&response, grant.operation())?;
        Ok((response, token))
    }

    async fn accounts_post(
        &self,
        endpoint: &str,
        body: AccountsPost<'_>,
        timeout: Duration,
    ) -> Result<ApiResp, LarkError> {
        let request = self
            .config
            .non_replaying_http_client
            .post(endpoint)?
            .header(
                header::USER_AGENT,
                header::HeaderValue::from_static(USER_AGENT),
            );
        let request = match body {
            AccountsPost::DeviceAuthorization { basic_auth, fields } => request
                .header_str("Authorization", basic_auth)?
                .form(fields),
            AccountsPost::Grant(grant, proof) => {
                let request = match proof {
                    Some(proof) => request.header_str("DPoP", proof)?,
                    None => request,
                };
                match grant {
                    AccountsGrant::Refresh(body) => request
                        .header(
                            header::CONTENT_TYPE,
                            header::HeaderValue::from_static("application/json; charset=utf-8"),
                        )
                        .json(body)
                        .map_err(LarkError::request_json)?,
                    AccountsGrant::Device(fields) => request.form(&fields),
                }
            }
            AccountsPost::Heartbeat => request,
        };

        let started = Instant::now();
        let response = tokio::time::timeout(timeout, request.send())
            .await
            .map_err(|_| TransportError::timeout(TimeoutPhase::Total))??;
        let status_code = response.status().as_u16();
        let header = response.headers().clone();
        let mut stream = response.into_bytes_stream();
        let mut raw_body = Vec::new();
        while let Some(chunk) =
            tokio::time::timeout(timeout.saturating_sub(started.elapsed()), stream.next())
                .await
                .map_err(|_| TransportError::body_timeout(status_code, &header))?
        {
            let chunk = chunk.map_err(|error| {
                TransportError::body(error, status_code, diagnostic_header_id(&header))
            })?;
            if chunk.len() > ACCOUNTS_BODY_LIMIT - raw_body.len() {
                return Err(TransportError::Body {
                    reason: BodyFailure::TooLarge,
                    status: Some(status_code),
                    log_id: diagnostic_header_id(&header).map(str::to_owned),
                    io: None,
                }
                .into());
            }
            raw_body.extend_from_slice(&chunk);
        }
        Ok(ApiResp {
            status_code,
            header,
            raw_body,
        })
    }
}

struct DevicePoll {
    deadline: Instant,
    interval: Duration,
}

impl DevicePoll {
    fn new(device: &DeviceAuthorization) -> Result<Self, LarkError> {
        if device.device_code.trim().is_empty() {
            return Err(LarkError::missing("device_code", "device code is empty"));
        }
        let deadline = Instant::now()
            .checked_add(Duration::from_secs(device.expires_in))
            .ok_or_else(|| {
                LarkError::out_of_range("expires_in", "device authorization expiry is out of range")
            })?;
        let interval = Duration::from_secs(if device.interval == 0 {
            DEFAULT_DEVICE_POLL_INTERVAL
        } else {
            device.interval
        });
        Ok(Self { deadline, interval })
    }

    async fn wait(&self) -> Result<Duration, LarkError> {
        tokio::time::sleep(
            self.interval
                .min(self.deadline.saturating_duration_since(Instant::now())),
        )
        .await;
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(TransportError::timeout(TimeoutPhase::Workflow).into());
        }
        Ok(remaining)
    }

    fn slow_down(&mut self) {
        self.interval = self.interval.saturating_add(Duration::from_secs(5));
    }
}

enum AccountsPost<'a> {
    DeviceAuthorization {
        basic_auth: &'a str,
        fields: &'a [(&'a str, &'a str)],
    },
    Grant(AccountsGrant<'a>, Option<&'a str>),
    Heartbeat,
}

#[derive(Clone, Copy)]
enum AccountsGrant<'a> {
    Refresh(&'a OAuthTokenRequestBody),
    Device([(&'a str, &'a str); 4]),
}

impl AccountsGrant<'_> {
    fn operation(self) -> &'static str {
        match self {
            Self::Refresh(_) => "DPoP refresh",
            Self::Device(_) => "DPoP device authorization",
        }
    }
}

#[derive(Deserialize)]
struct AccountsTokenResponse {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    error: String,
    #[serde(default, deserialize_with = "deserialize_status_message")]
    status_message: Option<String>,
    #[serde(flatten)]
    data: AccessTokenRespData,
}

impl AccountsTokenResponse {
    fn is_clock_rejection(&self) -> bool {
        self.code == CLOCK_SKEW_CODE && self.error == INVALID_DPOP_PROOF && self.has_no_tokens()
    }

    fn has_no_tokens(&self) -> bool {
        self.data.access_token.as_deref().is_none_or(str::is_empty)
            && self.data.refresh_token.as_deref().is_none_or(str::is_empty)
    }

    fn bind(
        &mut self,
        response: &ApiResp,
        key: &DPoPKey,
        operation: &str,
    ) -> Result<DPoPBinding, LarkError> {
        if response.status_code != 200 || self.code != 0 || !self.error.is_empty() {
            return Err(grant_rejection(response, operation));
        }
        if !self
            .data
            .token_type
            .as_deref()
            .is_some_and(|value| value.eq_ignore_ascii_case("DPoP"))
        {
            return Err(response.dpop_grant_error(DPoPError::ExpectedBoundToken));
        }
        let token = self
            .data
            .access_token
            .as_deref()
            .filter(|token| !token.trim().is_empty())
            .ok_or_else(|| response.missing_field("access_token"))?;
        let binding = DPoPBinding::new(token, key.clone())?;
        self.data.refresh_token = self
            .data
            .refresh_token
            .take()
            .filter(|token| !token.is_empty());
        Ok(binding)
    }
}

pub(super) fn grant_rejection(response: &ApiResp, operation: &str) -> LarkError {
    // Decode only safe signals. An invalid success payload must never obscure
    // the server's rejection or expose an echoed credential.
    #[derive(Default, Deserialize)]
    struct Diagnostics {
        code: Option<serde_json::Value>,
        log_id: Option<serde_json::Value>,
        error: Option<serde_json::Value>,
    }
    let fields = serde_json::from_slice::<Diagnostics>(&response.raw_body).unwrap_or_default();
    let error = fields.error.as_ref();
    let name = error
        .and_then(|e| e.as_str())
        .filter(|name| !name.is_empty());
    let reason = OAuthRejection::from_name(name.unwrap_or_default());
    let id = response.diagnostic_id().or_else(|| {
        [fields.log_id.as_ref(), error.and_then(|e| e.get("log_id"))]
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str())
            .find(|id| !id.trim().is_empty())
    });
    let code = fields
        .code
        .as_ref()
        .and_then(serde_json::Value::as_i64)
        .filter(|code| *code != 0);
    if let Some(code) = code {
        let mut rejection = CodeError::new(
            code,
            format!(
                "{operation} failed (HTTP {}, {reason})",
                response.status_code
            ),
        );
        rejection.status = Some(response.status_code);
        rejection.oauth_rejection = Some(reason);
        if let Some(id) = id {
            rejection = rejection.with_log_id(id);
        }
        return rejection.into();
    }
    if name.is_none() && !(200..300).contains(&response.status_code) {
        return response.status_error();
    }
    LarkError::OAuthTokenRejected {
        reason,
        code,
        status: Some(response.status_code),
        log_id: id.map(str::to_owned),
    }
}

pub(super) fn decode_grant<T: serde::de::DeserializeOwned>(
    response: &ApiResp,
    operation: &str,
) -> Result<T, LarkError> {
    response.decode_private().map_err(|error| {
        let rejection = grant_rejection(response, operation);
        if matches!(
            rejection,
            LarkError::OAuthTokenRejected {
                reason: OAuthRejection::Unspecified,
                ..
            }
        ) && (200..300).contains(&response.status_code)
        {
            error
        } else {
            rejection
        }
    })
}

fn deserialize_status_message<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    // An unexpected advisory shape must not discard successfully rotated credentials.
    match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::String(message) if !message.is_empty() => Ok(Some(message)),
        _ => Ok(None),
    }
}

fn adjust_from_date(clock: &OffsetDPoPClock, headers: &http::HeaderMap) -> bool {
    let mut dates = headers.get_all(header::DATE).iter();
    let Some(date) = dates.next().filter(|_| dates.next().is_none()) else {
        return false;
    };
    let timestamp = date
        .to_str()
        .ok()
        .and_then(|date| httpdate::parse_http_date(date).ok())
        .and_then(|date| date.duration_since(UNIX_EPOCH).ok())
        .and_then(|time| i64::try_from(time.as_secs()).ok())
        .filter(|&time| time > 0);
    timestamp.is_some_and(|time| clock.adjust_to_server_time(time).is_ok())
}

#[derive(Deserialize)]
struct HeartbeatResponse {
    code: i64,
    data: Option<HeartbeatData>,
}

#[derive(Deserialize)]
struct HeartbeatData {
    now: String,
}
