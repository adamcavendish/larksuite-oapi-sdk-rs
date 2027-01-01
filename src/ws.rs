//! Lark WebSocket long-connection event client.
//!
//! [`WsClient`] connects to the Lark WebSocket gateway, handles protobuf-framed
//! messages, reassembles fragmented payloads, and dispatches events to an
//! [`EventDispatcher`].
//!
//! # Example
//!
//! ```rust,no_run
//! use larksuite_oapi_sdk_rs::{LarkClient, EventDispatcher};
//!
//! # #[tokio::main]
//! # async fn main() {
//! let client = LarkClient::builder("APP_ID", "APP_SECRET").build().unwrap();
//! let dispatcher = EventDispatcher::new("VERIFICATION_TOKEN", "ENCRYPT_KEY");
//! client.ws_client(dispatcher).start().await.unwrap();
//! # }
//! ```

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::Arc;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use futures_util::stream::FuturesUnordered;
use futures_util::{FutureExt as _, SinkExt as _, StreamExt as _};
use http::header::{AUTHORIZATION, HeaderValue};
use prost::Message as ProstMessage;
use tokio::net::TcpStream;
use tokio::sync::{Mutex, watch};
use tokio::time::{sleep, timeout_at};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::Response;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::config::Config;
use crate::constants::HEADER_X_TARGET_SERVICE;
use crate::dpop::{DPoPBinding, DPoPError};
use crate::error::{
    EventError, IoError, LarkError, ResponseFieldFailure, TokenError, WebSocketFailure,
    WebSocketOperation,
};
use crate::event::EventDispatcher;
use crate::resp::ApiResp;
use crate::transport::SensitiveResource;

// ── Protobuf wire types (matching proto/ws.proto) ──

/// Protobuf frame definitions for the Lark WebSocket gateway (`proto/ws.proto`).
pub mod proto {
    /// A key-value metadata header attached to a WebSocket [`Frame`].
    #[derive(Clone, PartialEq, ::prost::Message)]
    pub struct Header {
        /// Header key.
        #[prost(string, required, tag = "1")]
        pub key: ::prost::alloc::string::String,
        /// Header value.
        #[prost(string, required, tag = "2")]
        pub value: ::prost::alloc::string::String,
    }

    /// Frame is the binary framing unit exchanged over the WebSocket connection.
    ///
    /// The Lark WebSocket gateway uses protobuf-encoded binary WebSocket messages.
    #[derive(Clone, PartialEq, ::prost::Message)]
    pub struct Frame {
        /// Monotonic sequence identifier for the frame.
        #[prost(uint64, required, tag = "1")]
        pub seq_id: u64,
        /// Log identifier for tracing.
        #[prost(uint64, required, tag = "2")]
        pub log_id: u64,
        /// Target gateway service identifier.
        #[prost(int32, required, tag = "3")]
        pub service: i32,
        /// Frame method (`0` = control, `1` = data).
        #[prost(int32, required, tag = "4")]
        pub method: i32,
        /// Key-value metadata headers.
        #[prost(message, repeated, tag = "5")]
        pub headers: ::prost::alloc::vec::Vec<Header>,
        /// Optional payload encoding descriptor.
        #[prost(string, optional, tag = "6")]
        pub payload_encoding: ::core::option::Option<::prost::alloc::string::String>,
        /// Optional payload content type descriptor.
        #[prost(string, optional, tag = "7")]
        pub payload_type: ::core::option::Option<::prost::alloc::string::String>,
        /// Optional binary frame payload.
        #[prost(bytes = "vec", optional, tag = "8")]
        pub payload: ::core::option::Option<::prost::alloc::vec::Vec<u8>>,
        /// Optional extended string log identifier.
        #[prost(string, optional, tag = "9")]
        pub log_id_new: ::core::option::Option<::prost::alloc::string::String>,
    }
}

// Frame method constants (matches Go SDK FrameType)
const METHOD_CONTROL: i32 = 0;
const METHOD_DATA: i32 = 1;

// Message type header values
const MSG_TYPE_EVENT: &str = "event";
const MSG_TYPE_PING: &str = "ping";
const MSG_TYPE_PONG: &str = "pong";

// Header key constants
const HEADER_TYPE: &str = "type";
const HEADER_SUM: &str = "sum";
const HEADER_SEQ: &str = "seq";
const HEADER_MESSAGE_ID: &str = "message_id";
const HEADER_BIZ_RT: &str = "biz_rt";
const HEADER_CHANNEL_TAG: &str = "channel_tag";

const QUERY_DEVICE_ID: &str = "device_id";
const QUERY_SERVICE_ID: &str = "service_id";

// Handshake error header keys (matching Go SDK consts)
const HEADER_HANDSHAKE_STATUS: &str = "Handshake-Status";
const HEADER_HANDSHAKE_AUTH_ERR_CODE: &str = "Handshake-Autherrcode";

// Handshake error codes (matching Go SDK consts)
const AUTH_FAILED: i64 = 514;
const FORBIDDEN: i64 = 403;
const EXCEED_CONN_LIMIT: i64 = 1000040350;

// The two retryable business codes from WebSocket endpoint discovery.
const SYSTEM_BUSY: i64 = 1;
const INTERNAL_ERROR: i64 = 1000040343;

// Keep the inbound liveness window aligned with the upstream Go SDK: allow
// two expected ping intervals plus a small scheduling/network grace period.
const PONG_GRACE_PERIOD: Duration = Duration::from_secs(5);

fn pong_wait(ping_interval_secs: u64) -> Duration {
    Duration::from_secs(ping_interval_secs.saturating_mul(2)) + PONG_GRACE_PERIOD
}

// ── WS endpoint response ──

#[derive(serde::Deserialize)]
struct WsEndpointData {
    #[serde(rename = "URL")]
    url: String,
    #[serde(rename = "ClientConfig")]
    client_config: Option<ClientConfig>,
}

#[derive(serde::Deserialize, Debug, Clone, Default)]
#[allow(dead_code)]
struct ClientConfig {
    #[serde(rename = "ReconnectCount", default)]
    reconnect_count: i32,
    #[serde(rename = "ReconnectInterval", default)]
    reconnect_interval: u64,
    #[serde(rename = "ReconnectNonce", default)]
    reconnect_nonce: u64,
    #[serde(rename = "PingInterval", default)]
    ping_interval: u64,
}

struct WsRunControl {
    shutdown_tx: watch::Sender<bool>,
    completion_tx: watch::Sender<bool>,
}

// Dropping start() must also release waiters, including when its task is aborted.
struct WsRunGuard<'a>(&'a WsClient);

impl Drop for WsRunGuard<'_> {
    fn drop(&mut self) {
        self.0.run_control.shutdown_tx.send_replace(true);
        self.0.set_connection_id(None);
        self.0.run_control.completion_tx.send_replace(true);
    }
}

impl WsRunControl {
    fn new() -> Self {
        Self {
            shutdown_tx: watch::Sender::new(false),
            completion_tx: watch::Sender::new(true),
        }
    }

    fn is_running(&self) -> bool {
        !*self.completion_tx.borrow()
    }

    fn close(&self) -> bool {
        if !self.is_running() {
            return false;
        }
        self.shutdown_tx.send_replace(true);
        true
    }

    fn is_shutdown(&self) -> bool {
        *self.shutdown_tx.borrow()
    }

    async fn cancelled(&self) {
        let _ = self
            .shutdown_tx
            .subscribe()
            .wait_for(|&closed| closed)
            .await;
    }

    async fn wait_for_completion(&self) {
        let _ = self.completion_tx.subscribe().wait_for(|&done| done).await;
    }
}

#[derive(serde::Serialize)]
struct UserBindingReq<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    channel_tag: Option<&'a str>,
}

// ── ACK response payload ──

#[derive(serde::Serialize)]
struct AckResponse {
    code: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    headers: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<String>,
}

// ── Fragment reassembly buffer ──

const FRAGMENT_TTL: Duration = Duration::from_secs(5);

struct FragEntry {
    sum: usize,
    // Allocate only for parts we have actually received. The gateway supplies
    // the count, and parts can arrive in any order.
    frames: BTreeMap<usize, Vec<u8>>,
    last_update: tokio::time::Instant,
}

impl FragEntry {
    fn new(sum: usize) -> Self {
        Self {
            sum,
            frames: BTreeMap::new(),
            last_update: tokio::time::Instant::now(),
        }
    }

    fn expired(&self) -> bool {
        self.last_update.elapsed() >= FRAGMENT_TTL
    }

    fn assemble(self) -> Vec<u8> {
        let mut payload = Vec::with_capacity(self.frames.values().map(Vec::len).sum());
        for part in self.frames.into_values() {
            payload.extend_from_slice(&part);
        }
        payload
    }
}

// ── Header helpers ──

fn get_header<'a>(headers: &'a [proto::Header], key: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|h| h.key == key)
        .map(|h| h.value.as_str())
}

fn make_header(key: &str, value: &str) -> proto::Header {
    proto::Header {
        key: key.to_string(),
        value: value.to_string(),
    }
}

fn new_ping_frame(service_id: i32, channel_tag: Option<&str>) -> proto::Frame {
    let mut headers = vec![make_header(HEADER_TYPE, MSG_TYPE_PING)];
    if let Some(channel_tag) = channel_tag.filter(|tag| !tag.is_empty()) {
        headers.push(make_header(HEADER_CHANNEL_TAG, channel_tag));
    }
    proto::Frame {
        seq_id: 0,
        log_id: 0,
        service: service_id,
        method: METHOD_CONTROL,
        headers,
        payload_encoding: None,
        payload_type: None,
        payload: None,
        log_id_new: None,
    }
}

fn append_ws_query_params(url: &mut url::Url, params: &HashMap<String, String>) {
    if params.is_empty() {
        return;
    }

    let retained = url
        .query_pairs()
        .filter(|(key, _)| !params.contains_key(key.as_ref()))
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect::<Vec<_>>();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(retained)
        .extend_pairs(params);
}

fn validate_connection_host(host: &str) -> Result<(), LarkError> {
    if host.contains(['/', '?', '#', '@', '\\'])
        || host.contains(char::is_whitespace)
        || url::Url::parse(&format!("ws://{host}")).is_err()
    {
        return Err(LarkError::invalid(
            "host",
            "invalid WebSocket connection host",
        ));
    }
    Ok(())
}

fn validate_connection_headers(headers: &HashMap<String, String>) -> Result<(), LarkError> {
    for name in headers.keys() {
        if http::HeaderName::try_from(name.as_str()).is_err() {
            return Err(LarkError::invalid(
                "header",
                "invalid WebSocket connection header name",
            ));
        }
        let lower = name.to_ascii_lowercase();
        if lower == "host"
            || lower == "connection"
            || lower == "upgrade"
            || lower.starts_with("sec-websocket-")
        {
            return Err(LarkError::invalid_parameter("header"));
        }
    }
    for value in headers.values() {
        if http::HeaderValue::try_from(value.as_str()).is_err() {
            return Err(LarkError::invalid_parameter("header"));
        }
    }
    Ok(())
}

fn parse_ws_endpoint_url(raw_url: &str) -> Result<url::Url, LarkError> {
    let url = url::Url::parse(raw_url).map_err(|_| EventError::Endpoint)?;
    if !matches!(url.scheme(), "ws" | "wss")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(EventError::Endpoint.into());
    }
    Ok(url)
}

fn replace_connection_host(raw_url: &str, host: Option<&str>) -> Result<String, LarkError> {
    let Some(host) = host else {
        return Ok(raw_url.to_string());
    };
    validate_connection_host(host)?;
    let mut url = parse_ws_endpoint_url(raw_url)?;
    let authority = url::Url::parse(&format!("{}://{host}", url.scheme()))
        .map_err(|_| LarkError::invalid("host", "invalid WebSocket connection host"))?;
    url.set_host(authority.host_str())
        .map_err(|_| LarkError::invalid("host", "invalid WebSocket connection host"))?;
    url.set_port(authority.port())
        .map_err(|_| LarkError::invalid("host", "invalid WebSocket connection host"))?;
    Ok(url.into())
}

fn validate_connection_config(
    connection_host: Option<&str>,
    connection_headers: &HashMap<String, String>,
) -> Result<(), LarkError> {
    if let Some(host) = connection_host {
        validate_connection_host(host)?;
    }
    validate_connection_headers(connection_headers)
}

fn ws_query_param(url: &url::Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find_map(|(candidate, value)| (candidate == key).then(|| value.into_owned()))
}

fn sanitize_ws_url(raw_url: &str) -> String {
    url::Url::parse(raw_url)
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_else(|_| "WebSocket endpoint".into())
}

// ── WebSocket client ──

type LifecycleCallback = Arc<dyn Fn() + Send + Sync>;
type ErrorCallback = Arc<dyn Fn(&LarkError) + Send + Sync>;
type WsConnectFuture = Pin<
    Box<
        dyn Future<Output = Result<(WebSocketStream<MaybeTlsStream<TcpStream>>, Response), WsError>>
            + Send,
    >,
>;
type WsConnector = Arc<dyn Fn(String, HashMap<String, String>) -> WsConnectFuture + Send + Sync>;

/// Supplies a current tenant access token for WebSocket endpoint discovery.
///
/// The provider owns caching and refresh. The client requests a token before
/// each bootstrap, including reconnects, and may drop the pending future when
/// the connection is closed.
pub trait TenantAccessTokenProvider: Send + Sync {
    /// Return the raw tenant access token without a `Bearer ` prefix.
    /// Provider messages are redacted. API error codes and log IDs can reach
    /// logs and error callbacks, so keep credentials out of diagnostic IDs.
    fn retrieve_token(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<String, LarkError>> + Send + '_>>;
}

/// Supplies a current DPoP-bound tenant access token for WebSocket discovery.
///
/// Return the token and its original signing key together. The provider owns
/// caching and refresh. Each discovery, including a reconnect, requests a
/// fresh snapshot. Shutdown can cancel a pending lookup. Keep credentials
/// out of diagnostic IDs, which may reach the error callback.
pub trait TenantDPoPBindingProvider: Send + Sync {
    /// Retrieve the binding for this discovery attempt.
    fn retrieve_binding(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<DPoPBinding, LarkError>> + Send + '_>>;
}

fn tenant_authorization(scheme: &str, token: &str) -> Result<HeaderValue, ConnectionDisposition> {
    let invalid_token = || ConnectionDisposition::Stop(TokenError::InvalidTenantToken.into());
    if token.is_empty() || token.bytes().any(|byte| byte.is_ascii_whitespace()) {
        return Err(invalid_token());
    }
    let mut header =
        HeaderValue::from_str(&format!("{scheme} {token}")).map_err(|_| invalid_token())?;
    header.set_sensitive(true);
    Ok(header)
}

fn discovery_proof(
    config: &Config,
    binding: &DPoPBinding,
    url: &str,
) -> Result<HeaderValue, LarkError> {
    let now = config
        .dpop_clock
        .now_unix_seconds()
        .map_err(|_| DPoPError::Clock)?;
    let proof = binding.websocket_proof(url, now)?;
    let mut header = HeaderValue::from_str(&proof)
        .map_err(|_| LarkError::invalid("DPoP", "invalid WebSocket DPoP proof header"))?;
    header.set_sensitive(true);
    Ok(header)
}

fn websocket_error(operation: WebSocketOperation, error: WsError) -> LarkError {
    let mut io = None;
    let reason = match error {
        WsError::Io(error) => {
            io = Some(IoError::extract(&error));
            WebSocketFailure::Io
        }
        WsError::Tls(_) => WebSocketFailure::Tls,
        WsError::ConnectionClosed | WsError::AlreadyClosed => WebSocketFailure::Closed,
        WsError::Capacity(_) | WsError::WriteBufferFull(_) => WebSocketFailure::Capacity,
        WsError::Http(_) | WsError::HttpFormat(_) => WebSocketFailure::Handshake,
        WsError::Url(_) => WebSocketFailure::Url,
        WsError::Protocol(_) | WsError::Utf8 | WsError::AttackAttempt => WebSocketFailure::Protocol,
    };
    EventError::WebSocket {
        operation,
        reason,
        io,
    }
    .into()
}

/// Controls a running trusted-user WebSocket channel.
///
/// Obtain this handle from [`WsClient::control`] before moving the client into
/// [`WsClient::start`]. It tracks the current connection across reconnects.
#[derive(Clone)]
pub struct WsClientControl {
    config: Arc<Config>,
    domain: String,
    headers: HashMap<String, String>,
    channel_tag: Option<String>,
    connection_id: Arc<RwLock<Option<String>>>,
    run_control: Arc<WsRunControl>,
}

impl WsClientControl {
    /// Request shutdown of the active WebSocket run.
    ///
    /// This is safe to call from a lifecycle callback. Use
    /// [`Self::close_and_wait`] outside callbacks when teardown must complete
    /// before releasing dependent resources.
    pub fn close(&self) {
        let _ = self.run_control.close();
    }

    /// Request shutdown and wait for the active run to finish.
    ///
    /// If the client has not been started, this returns immediately.
    pub async fn close_and_wait(&self) {
        if self.run_control.close() {
            self.run_control.wait_for_completion().await;
        }
    }

    /// Return the connected WebSocket's current device ID, if it is ready.
    pub fn connection_id(&self) -> Option<String> {
        self.connection_id.read().ok().and_then(|id| id.clone())
    }

    /// Bind a user access token to the current trusted-user channel.
    pub async fn attach_user(&self, user_access_token: &str) -> Result<(), LarkError> {
        self.post_user_binding(user_access_token, "bind_user").await
    }

    /// Remove a user access token from the current trusted-user channel.
    pub async fn detach_user(&self, user_access_token: &str) -> Result<(), LarkError> {
        self.post_user_binding(user_access_token, "unbind_user")
            .await
    }

    async fn post_user_binding(
        &self,
        user_access_token: &str,
        action: &str,
    ) -> Result<(), LarkError> {
        if user_access_token.is_empty() {
            return Err(LarkError::missing_parameter("user_access_token"));
        }

        let connection_id = self
            .connection_id()
            .ok_or_else(|| LarkError::invalid("connection", "WebSocket connection is not ready"))?;
        let mut request_url = url::Url::parse(self.domain.trim_end_matches('/'))
            .map_err(|_| LarkError::invalid_parameter("domain"))?;
        request_url
            .path_segments_mut()
            .map_err(|_| LarkError::invalid("domain", "invalid WebSocket domain"))?
            .extend([
                "open-apis",
                "event",
                "v1",
                "connections",
                &connection_id,
                action,
            ]);

        let request_url = crate::url_resolver::resolve(
            self.config.platform_url_resolver.as_ref(),
            request_url.as_str(),
        )?;
        let mut request = self.config.http_client.post(&request_url)?;
        for (key, value) in &self.headers {
            request = request
                .header_str(key, value)
                .map_err(|_| LarkError::invalid_parameter("header"))?;
        }
        // Binding credentials and JSON payload semantics must not be overridden
        // by custom WebSocket bootstrap headers.
        let request = request
            .header_str("locale", "zh")
            .map_err(|_| LarkError::invalid_parameter("locale"))?
            .header_str("Authorization", &format!("Bearer {user_access_token}"))
            .map_err(|_| LarkError::invalid_parameter("user_access_token"))?
            .header_str("Content-Type", "application/json")
            .map_err(|_| LarkError::invalid_parameter("content_type"))?;

        let started = tokio::time::Instant::now();
        let response = request
            .json(&UserBindingReq {
                channel_tag: self.channel_tag.as_deref(),
            })
            .map_err(LarkError::request_json)?
            .send()
            .await?;
        let api_resp = crate::transport::buffer_response(
            response,
            self.config.req_timeout.saturating_sub(started.elapsed()),
            Some(SensitiveResource::WsUserBinding),
        )
        .await?;
        api_resp
            .decode_json_for::<serde::de::IgnoredAny>(Some(SensitiveResource::WsUserBinding))?;

        Ok(())
    }
}

pub struct WsClient {
    config: Arc<Config>,
    dispatcher: Arc<EventDispatcher>,
    domain: String,
    headers: HashMap<String, String>,
    tenant_access_token_provider: Option<Arc<dyn TenantAccessTokenProvider>>,
    tenant_dpop_binding_provider: Option<Arc<dyn TenantDPoPBindingProvider>>,
    connection_host: Option<String>,
    connection_headers: HashMap<String, String>,
    channel_tag: Option<String>,
    websocket_query_params: HashMap<String, String>,
    connection_id: Arc<RwLock<Option<String>>>,
    log_level: Option<tracing::Level>,
    ping_interval: Arc<AtomicU64>,
    reconnect_interval: Arc<AtomicU64>,
    reconnect_nonce: Arc<AtomicU64>,
    reconnect_count: Arc<std::sync::atomic::AtomicI64>,
    auto_reconnect: Arc<AtomicBool>,
    run_control: Arc<WsRunControl>,
    write_timeout: Duration,
    websocket_connector: WsConnector,
    on_ready: Option<LifecycleCallback>,
    on_error: Option<ErrorCallback>,
    on_reconnecting: Option<LifecycleCallback>,
    on_reconnected: Option<LifecycleCallback>,
    on_disconnected: Option<LifecycleCallback>,
}

struct WsEndpoint {
    url: String,
    service_id: i32,
    connection_id: Option<String>,
}

// Decide at the failure site. A provider and the gateway can return the same
// API code with different retry semantics.
#[derive(Debug)]
enum ConnectionDisposition {
    Retry(LarkError),
    Stop(LarkError),
}

impl From<LarkError> for ConnectionDisposition {
    fn from(error: LarkError) -> Self {
        Self::Retry(error)
    }
}

impl ConnectionDisposition {
    fn handshake(response: Response) -> Self {
        let (parts, _) = response.into_parts();
        let header_code = |name: &str| parts.headers.get(name)?.to_str().ok()?.parse::<i64>().ok();
        let code = header_code(HEADER_HANDSHAKE_STATUS).filter(|code| *code != 0);
        let status = parts.status.as_u16();
        let auth_code = header_code(HEADER_HANDSHAKE_AUTH_ERR_CODE);
        let rejection = EventError::Handshake {
            status,
            code,
            auth_code,
            log_id: crate::resp::diagnostic_header_id(&parts.headers).map(str::to_owned),
        };
        // The gateway falls back to the HTTP status only for reconnect decisions.
        match (code.unwrap_or(i64::from(status)), auth_code) {
            (FORBIDDEN, _) | (AUTH_FAILED, Some(EXCEED_CONN_LIMIT)) => Self::Stop(rejection.into()),
            _ => Self::Retry(rejection.into()),
        }
    }
}

struct WsGateway<'a> {
    client: &'a WsClient,
}

struct WsSession<'a> {
    client: &'a WsClient,
    service_id: i32,
    frames: WsFrameHandler<'a>,
}

struct WsFrameHandler<'a> {
    client: &'a WsClient,
    pending_frags: HashMap<String, FragEntry>,
}

fn ws_log_enabled(log_level: Option<tracing::Level>, level: tracing::Level) -> bool {
    log_level.is_none_or(|max| level <= max)
}

impl WsClient {
    #[cfg(feature = "channel")]
    pub(crate) fn dispatcher(&self) -> Arc<EventDispatcher> {
        Arc::clone(&self.dispatcher)
    }

    pub fn new(config: Config, dispatcher: EventDispatcher) -> Self {
        let domain = config.base_url.clone();
        let log_level = config.log_level;
        Self {
            config: Arc::new(config),
            dispatcher: Arc::new(dispatcher),
            domain,
            headers: HashMap::new(),
            tenant_access_token_provider: None,
            tenant_dpop_binding_provider: None,
            connection_host: None,
            connection_headers: HashMap::new(),
            channel_tag: None,
            websocket_query_params: HashMap::new(),
            connection_id: Arc::new(RwLock::new(None)),
            log_level,
            ping_interval: Arc::new(AtomicU64::new(120)),
            reconnect_interval: Arc::new(AtomicU64::new(120)),
            reconnect_nonce: Arc::new(AtomicU64::new(30)),
            reconnect_count: Arc::new(std::sync::atomic::AtomicI64::new(-1)),
            auto_reconnect: Arc::new(AtomicBool::new(true)),
            run_control: Arc::new(WsRunControl::new()),
            write_timeout: Duration::from_secs(10),
            websocket_connector: Arc::new(|url, headers| {
                Box::pin(async move {
                    if headers.is_empty() {
                        return connect_async(url).await;
                    }
                    let mut request = url.into_client_request()?;
                    for (name, value) in headers {
                        let name = http::HeaderName::try_from(name).expect("validated header name");
                        let value =
                            http::HeaderValue::try_from(value).expect("validated header value");
                        request.headers_mut().insert(name, value);
                    }
                    connect_async(request).await
                })
            }),
            on_ready: None,
            on_error: None,
            on_reconnecting: None,
            on_reconnected: None,
            on_disconnected: None,
        }
    }

    /// Disable automatic reconnection. When set to `false`, `start()` will
    /// return after the first connection closes instead of reconnecting.
    pub fn auto_reconnect(self, enable: bool) -> Self {
        self.auto_reconnect.store(enable, Ordering::Relaxed);
        self
    }

    /// Sets an upper bound for an individual WebSocket write, including time
    /// spent waiting for the shared connection writer. A zero duration keeps
    /// the default ten-second bound.
    pub fn write_timeout(mut self, timeout: Duration) -> Self {
        if !timeout.is_zero() {
            self.write_timeout = timeout;
        }
        self
    }

    /// Replaces the WebSocket connection factory for this client. This is
    /// useful when an application needs a custom proxy, TLS, or test transport;
    /// it affects only the gateway dial, not the HTTP bootstrap request.
    pub fn websocket_connector<F, Fut>(mut self, connector: F) -> Self
    where
        F: Fn(String) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(WebSocketStream<MaybeTlsStream<TcpStream>>, Response), WsError>>
            + Send
            + 'static,
    {
        self.websocket_connector = Arc::new(move |url, _headers| Box::pin(connector(url)));
        self
    }

    /// Replaces the WebSocket connection factory and receives handshake headers.
    pub fn websocket_connector_with_headers<F, Fut>(mut self, connector: F) -> Self
    where
        F: Fn(String, HashMap<String, String>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<(WebSocketStream<MaybeTlsStream<TcpStream>>, Response), WsError>>
            + Send
            + 'static,
    {
        self.websocket_connector = Arc::new(move |url, headers| Box::pin(connector(url, headers)));
        self
    }

    /// Set the OpenAPI domain used to request the WebSocket endpoint.
    ///
    /// Defaults to the [`Config`] base URL (`https://open.feishu.cn` unless the
    /// client builder overrides it). Set this to
    /// `https://open.larksuite.com` for Lark global tenants.
    pub fn domain(mut self, domain: impl Into<String>) -> Self {
        self.domain = domain.into();
        self
    }

    /// Set custom headers that will be added to the bootstrap HTTP request
    /// to the WebSocket endpoint.
    ///
    /// Mirrors the Go SDK's `WithHeaders` option.
    pub fn headers(mut self, headers: HashMap<String, String>) -> Self {
        self.headers = headers;
        self
    }

    /// Authenticate endpoint discovery with an externally supplied Bearer tenant token.
    ///
    /// For a DPoP-bound token, use [`Self::tenant_dpop_binding_provider`].
    ///
    /// This mode uses `/callback/ws/v2/endpoint`, which must be available on the
    /// configured domain. The provider supplies the bootstrap Authorization
    /// header. The token is used only for endpoint discovery.
    ///
    /// ClientAssertion and trusted-user channel tags are incompatible with this
    /// mode. A nonblank AppID is required even though the request body is
    /// empty JSON. The configured AppSecret is unused.
    pub fn tenant_access_token_provider(
        mut self,
        provider: Arc<dyn TenantAccessTokenProvider>,
    ) -> Self {
        self.tenant_access_token_provider = Some(provider);
        self
    }

    /// Sign each `POST /callback/ws/v2/endpoint` with a bound tenant token.
    ///
    /// This opt-in mode uses the provider's key and the configured DPoP clock.
    /// It requires a nonblank AppID and ignores AppSecret. Do not combine it
    /// with the Bearer provider, ClientAssertion, a channel tag or manual
    /// Authorization or DPoP headers. Signed requests never follow redirects.
    /// Neither credential header is forwarded to the WebSocket handshake.
    #[must_use]
    pub fn tenant_dpop_binding_provider(
        mut self,
        provider: Arc<dyn TenantDPoPBindingProvider>,
    ) -> Self {
        self.tenant_dpop_binding_provider = Some(provider);
        self
    }

    /// Overrides only the WebSocket gateway host, preserving scheme, path, and query.
    pub fn connection_host(mut self, host: impl Into<String>) -> Self {
        self.connection_host = Some(host.into());
        self
    }

    /// Sets headers used only for WebSocket handshakes, including reconnects.
    pub fn connection_headers(mut self, headers: HashMap<String, String>) -> Self {
        self.connection_headers = headers;
        self
    }

    /// Set the trusted-user channel tag sent during bootstrap and pings.
    pub fn channel_tag(mut self, channel_tag: impl Into<String>) -> Self {
        self.channel_tag = match channel_tag.into() {
            channel_tag if channel_tag.is_empty() => None,
            channel_tag => Some(channel_tag),
        };
        self
    }

    /// Add query parameters to the server-provided WebSocket gateway URL.
    ///
    /// Entries with empty keys are ignored. Supplied keys replace values from
    /// the endpoint URL returned by Lark.
    pub fn websocket_query_params(mut self, params: HashMap<String, String>) -> Self {
        self.websocket_query_params = params
            .into_iter()
            .filter(|(key, _)| !key.is_empty())
            .collect();
        self
    }

    /// Obtain a handle for binding users after this client connects.
    pub fn control(&self) -> WsClientControl {
        WsClientControl {
            config: Arc::clone(&self.config),
            domain: self.domain.clone(),
            headers: self.headers.clone(),
            channel_tag: self.channel_tag.clone(),
            connection_id: Arc::clone(&self.connection_id),
            run_control: Arc::clone(&self.run_control),
        }
    }

    /// Set the maximum tracing level emitted by this WebSocket client.
    ///
    /// This mirrors the Go SDK's `WithLogLevel` option while keeping Rust's
    /// [`tracing`] subscriber as the logging backend.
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

    fn log_enabled(&self, level: tracing::Level) -> bool {
        ws_log_enabled(self.log_level, level)
    }

    fn invoke_callback(&self, name: &'static str, callback: impl FnOnce()) {
        if catch_unwind(AssertUnwindSafe(callback)).is_err()
            && self.log_enabled(tracing::Level::ERROR)
        {
            tracing::error!("ws {name} callback panicked");
        }
    }

    fn apply_config(&self, conf: &ClientConfig) {
        self.reconnect_count
            .store(i64::from(conf.reconnect_count), Ordering::Relaxed);
        if conf.ping_interval > 0 {
            self.ping_interval
                .store(conf.ping_interval, Ordering::Relaxed);
        }
        if conf.reconnect_interval > 0 {
            self.reconnect_interval
                .store(conf.reconnect_interval, Ordering::Relaxed);
        }
        if conf.reconnect_nonce > 0 {
            self.reconnect_nonce
                .store(conf.reconnect_nonce, Ordering::Relaxed);
        }
    }

    /// Run the WebSocket connection. Automatic reconnects follow the gateway
    /// retry budget. Empty assertions, malformed tenant tokens, permanent
    /// bootstrap rejections, forbidden gateways and connection limits end
    /// automatic reconnects and return the reported error.
    /// With reconnects disabled, runtime failures go to the error callback
    /// and the run returns after one attempt. Invalid gateway settings,
    /// missing credentials and a missing AppID in tenant token mode fail
    /// before token retrieval.
    pub async fn start(self) -> Result<(), LarkError> {
        // A control handle can subscribe after the run has already started.
        self.run_control.completion_tx.send_replace(false);
        let _run = WsRunGuard(&self);
        self.run().await
    }

    fn validate_bootstrap(&self) -> Result<(), LarkError> {
        validate_connection_config(self.connection_host.as_deref(), &self.connection_headers)?;
        if self.tenant_dpop_binding_provider.is_some() {
            if self.domain.contains(['?', '#']) {
                return Err(LarkError::invalid(
                    "domain",
                    "WebSocket DPoP domain cannot include a query or fragment",
                ));
            }
            if self.tenant_access_token_provider.is_some() {
                return Err(LarkError::conflict(
                    "provider",
                    "choose one WebSocket tenant token provider",
                ));
            }
            if self
                .headers
                .keys()
                .chain(self.connection_headers.keys())
                .any(|name| {
                    name.eq_ignore_ascii_case("authorization") || name.eq_ignore_ascii_case("dpop")
                })
                || self.config.default_headers.contains_key(AUTHORIZATION)
                || self.config.default_headers.contains_key("dpop")
            {
                return Err(LarkError::conflict(
                    "Authorization",
                    "WebSocket DPoP discovery owns Authorization and DPoP headers",
                ));
            }
        }
        if self.tenant_access_token_provider.is_some()
            || self.tenant_dpop_binding_provider.is_some()
        {
            if self.config.app_id.trim().is_empty() {
                return Err(LarkError::missing(
                    "app_id",
                    "WebSocket tenant token bootstrap requires an AppID",
                ));
            }
            if self.config.client_assertion_provider.is_some() {
                return Err(LarkError::conflict(
                    "provider",
                    "WebSocket tenant token and ClientAssertion providers cannot be combined",
                ));
            }
            if self.channel_tag.is_some() {
                return Err(LarkError::unsupported(
                    "channel_tag",
                    "WebSocket tenant token bootstrap does not support a channel tag",
                ));
            }
        } else if self.config.client_assertion_provider.is_none()
            && self.config.app_secret.is_empty()
        {
            return Err(LarkError::missing(
                "app_secret",
                "WebSocket bootstrap requires an AppSecret or a credential provider",
            ));
        }
        Ok(())
    }

    async fn run(&self) -> Result<(), LarkError> {
        self.validate_bootstrap()?;
        let mut consecutive_failures: u32 = 0;
        // A clean peer close resets the failure budget but still replaces a connection.
        let mut was_reconnecting = false;
        loop {
            if self.run_control.is_shutdown() {
                return Ok(());
            }
            let result = self.run_once(was_reconnecting).await;
            match &result {
                Ok(()) => {
                    if self.log_enabled(tracing::Level::INFO) {
                        tracing::info!("ws connection closed");
                    }
                    consecutive_failures = 0;
                }
                Err(ConnectionDisposition::Retry(e) | ConnectionDisposition::Stop(e)) => {
                    if self.log_enabled(tracing::Level::WARN) {
                        tracing::warn!(
                            status = e.status(),
                            code = e.api_code(),
                            timeout = e.is_timeout(),
                            "ws connection error"
                        );
                    }
                    if let Some(ref handler) = self.on_error {
                        self.invoke_callback("error", || handler(e));
                    }
                    consecutive_failures += 1;
                }
            }
            if self.run_control.is_shutdown() {
                return Ok(());
            }
            if !self.auto_reconnect.load(Ordering::Relaxed) {
                return Ok(());
            }
            if let Err(ConnectionDisposition::Stop(error)) = result {
                return Err(error);
            }
            let reconnect_count = self.reconnect_count.load(Ordering::Relaxed);
            if reconnect_count >= 0
                && i64::from(consecutive_failures) > reconnect_count
                && let Err(ConnectionDisposition::Retry(error)) = result
            {
                return Err(EventError::ReconnectExhausted {
                    retries: reconnect_count,
                    source: Box::new(error),
                }
                .into());
            }
            // Fast reconnect (5s) on first failure after a working connection.
            // Use server-configured interval on repeated failures to avoid
            // hammering the endpoint.
            let wait = if consecutive_failures <= 1 {
                Duration::from_secs(5)
            } else {
                let interval = self.reconnect_interval.load(Ordering::Relaxed);
                let nonce = self.reconnect_nonce.load(Ordering::Relaxed);
                let jitter = if nonce > 0 {
                    uuid::Uuid::new_v4().as_u64_pair().0 % nonce
                } else {
                    0
                };
                Duration::from_secs(interval + jitter)
            };
            if self.log_enabled(tracing::Level::INFO) {
                tracing::info!("reconnecting in {wait:?}");
            }
            was_reconnecting = true;
            if let Some(ref handler) = self.on_reconnecting {
                self.invoke_callback("reconnecting", handler.as_ref());
            }
            tokio::select! {
                _ = self.run_control.cancelled() => return Ok(()),
                _ = sleep(wait) => {}
            }
        }
    }

    async fn run_once(&self, was_reconnecting: bool) -> Result<(), ConnectionDisposition> {
        let gateway = WsGateway { client: self };
        let endpoint = gateway.endpoint();
        tokio::pin!(endpoint);
        let endpoint = tokio::select! {
            _ = self.run_control.cancelled() => return Ok(()),
            result = &mut endpoint => result,
        }?;
        if self.log_enabled(tracing::Level::INFO) {
            tracing::info!(
                "connecting to ws endpoint: {}",
                sanitize_ws_url(&endpoint.url)
            );
        }

        let connection_url =
            replace_connection_host(&endpoint.url, self.connection_host.as_deref())?;
        let connect = (self.websocket_connector)(connection_url, self.connection_headers.clone());
        tokio::pin!(connect);
        let connected = tokio::select! {
            _ = self.run_control.cancelled() => return Ok(()),
            result = &mut connect => result,
        };
        // Tungstenite returns rejected upgrades as HTTP errors. A custom
        // connector can also return the response alongside a candidate stream.
        let ws_stream = match connected {
            Ok((stream, response))
                if response.status() == http::StatusCode::SWITCHING_PROTOCOLS =>
            {
                stream
            }
            Ok((_, response)) | Err(WsError::Http(response)) => {
                return Err(ConnectionDisposition::handshake(response));
            }
            Err(error) => {
                return Err(websocket_error(WebSocketOperation::Connect, error).into());
            }
        };

        if self.run_control.is_shutdown() {
            return Ok(());
        }
        self.set_connection_id(endpoint.connection_id);

        if self.log_enabled(tracing::Level::INFO) {
            tracing::info!("ws connected");
        }
        if was_reconnecting && let Some(ref handler) = self.on_reconnected {
            self.invoke_callback("reconnected", handler.as_ref());
        }
        if !self.run_control.is_shutdown()
            && let Some(ref handler) = self.on_ready
        {
            self.invoke_callback("ready", handler.as_ref());
        }

        let session_result = if self.run_control.is_shutdown() {
            Ok(())
        } else {
            WsSession::new(self, endpoint.service_id)
                .run(ws_stream)
                .await
        };
        self.set_connection_id(None);
        if let Some(ref handler) = self.on_disconnected {
            self.invoke_callback("disconnected", handler.as_ref());
        }
        session_result.map_err(ConnectionDisposition::Retry)
    }

    fn set_connection_id(&self, connection_id: Option<String>) {
        if let Ok(mut current) = self.connection_id.write() {
            *current = connection_id;
        }
    }

    async fn send_message<S>(
        &self,
        write: &Arc<Mutex<S>>,
        message: Message,
    ) -> Result<(), LarkError>
    where
        S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
    {
        send_message_with_timeout(write, message, self.write_timeout).await
    }
}

impl<'a> WsGateway<'a> {
    async fn endpoint(&self) -> Result<WsEndpoint, ConnectionDisposition> {
        let base = self.client.domain.trim_end_matches('/');
        let config = &self.client.config;
        let binding = match &self.client.tenant_dpop_binding_provider {
            Some(provider) => Some(
                provider
                    .retrieve_binding()
                    .await
                    .map_err(|error| error.redact_provider(TokenError::Provider))?,
            ),
            None => None,
        };
        let authorization = if let Some(binding) = &binding {
            Some(tenant_authorization("DPoP", binding.access_token())?)
        } else if let Some(provider) = &self.client.tenant_access_token_provider {
            let token = provider
                .retrieve_token()
                .await
                .map_err(|error| error.redact_provider(TokenError::Provider))?;
            Some(tenant_authorization("Bearer", &token)?)
        } else {
            None
        };
        let (url, body, target_service_header) = if authorization.is_some() {
            (
                format!("{base}/callback/ws/v2/endpoint"),
                serde_json::json!({}),
                None,
            )
        } else {
            self.legacy_bootstrap(base).await?
        };
        let url = crate::url_resolver::resolve(config.platform_url_resolver.as_ref(), &url)?;
        let proof = binding
            .map(|binding| discovery_proof(config, &binding, &url))
            .transpose()
            .map_err(ConnectionDisposition::Stop)?;

        let http_client = if proof.is_some() {
            &config.non_replaying_http_client
        } else {
            &config.http_client
        };
        let mut req = http_client
            .post(&url)
            .map_err(LarkError::from)?
            .header_str("locale", "zh")
            .map_err(|_| LarkError::invalid_parameter("locale"))?;

        for (key, value) in &self.client.headers {
            if (authorization.is_some() && key.eq_ignore_ascii_case(AUTHORIZATION.as_str()))
                || (target_service_header.is_some()
                    && key.eq_ignore_ascii_case(HEADER_X_TARGET_SERVICE))
            {
                continue;
            }
            req = req
                .header_str(key, value)
                .map_err(|_| LarkError::invalid_parameter("header"))?;
        }
        if let Some(ref aud) = target_service_header {
            req = req
                .header_str(HEADER_X_TARGET_SERVICE, aud)
                .map_err(|_| LarkError::invalid_parameter("target_service"))?;
        }

        let resource = if let Some(authorization) = authorization {
            req = req.header(AUTHORIZATION, authorization);
            SensitiveResource::WsTenantToken
        } else {
            SensitiveResource::WsBootstrap
        };

        if let Some(header) = proof {
            req = req.header(http::HeaderName::from_static("dpop"), header);
        }

        let started = tokio::time::Instant::now();
        let response = req
            .json(&body)
            .map_err(LarkError::request_json)?
            .send()
            .await
            .map_err(LarkError::from)?;
        let response = crate::transport::buffer_response(
            response,
            config.req_timeout.saturating_sub(started.elapsed()),
            Some(resource),
        )
        .await?;
        let (mut url, config) = Self::decode_endpoint(response, resource)?;
        if let Some(ref config) = config {
            self.client.apply_config(config);
        }

        append_ws_query_params(&mut url, &self.client.websocket_query_params);
        let service_id = ws_query_param(&url, QUERY_SERVICE_ID)
            .and_then(|value| value.parse::<i32>().ok())
            .unwrap_or(0);

        Ok(WsEndpoint {
            connection_id: ws_query_param(&url, QUERY_DEVICE_ID),
            url: url.into(),
            service_id,
        })
    }

    async fn legacy_bootstrap(
        &self,
        base: &str,
    ) -> Result<(String, serde_json::Value, Option<String>), ConnectionDisposition> {
        let mut url = format!("{base}/callback/ws/endpoint");
        let mut body = serde_json::json!({
            "AppID": self.client.config.app_id,
            "AppSecret": self.client.config.app_secret,
        });
        if let Some(channel_tag) = &self.client.channel_tag {
            body["ChannelTag"] = serde_json::Value::String(channel_tag.clone());
        }
        let mut target_service_header = None;

        if let Some(ref provider) = self.client.config.client_assertion_provider {
            let aud = extract_ws_aud(&self.client.domain).map_err(ConnectionDisposition::Stop)?;
            let assertion = provider
                .retrieve_token(&aud)
                .await
                .map_err(|error| error.redact_provider(TokenError::AssertionProvider))?;
            if assertion.value.is_empty() {
                return Err(ConnectionDisposition::Stop(
                    TokenError::EmptyAssertion.into(),
                ));
            }
            body["AppSecret"] = serde_json::Value::String(String::new());
            body["ClientAssertion"] = serde_json::Value::String(assertion.value);
            if let Some(ref target) = assertion.target_info {
                let target_service = if target.target_service.contains("://") {
                    target.target_service.clone()
                } else {
                    format!("https://{}", target.target_service)
                };
                url = format!(
                    "{}{}/callback/ws/endpoint",
                    target_service.trim_end_matches('/'),
                    target.target_prefix
                );
                target_service_header = Some(aud);
            }
        }

        Ok((url, body, target_service_header))
    }

    fn decode_endpoint(
        api_resp: ApiResp,
        resource: SensitiveResource,
    ) -> Result<(url::Url, Option<ClientConfig>), ConnectionDisposition> {
        let raw = api_resp
            .decode_json_for::<WsEndpointData>(Some(resource))
            .map_err(|error| match &error {
                LarkError::Api(api)
                    if api_resp.status_code == 200
                        && !matches!(api.code, SYSTEM_BUSY | INTERNAL_ERROR) =>
                {
                    ConnectionDisposition::Stop(error)
                }
                _ => ConnectionDisposition::Retry(error),
            })?;
        if api_resp.status_code != 200 {
            return Err(api_resp.status_error().into());
        }
        let data = raw.data.ok_or_else(|| api_resp.missing_field("data"))?;
        let url = parse_ws_endpoint_url(&data.url)
            .map_err(|_| api_resp.invalid_field("data.URL", ResponseFieldFailure::Invalid))?;
        Ok((url, data.client_config))
    }
}

impl<'a> WsSession<'a> {
    fn new(client: &'a WsClient, service_id: i32) -> Self {
        Self {
            client,
            service_id,
            frames: WsFrameHandler {
                client,
                pending_frags: HashMap::new(),
            },
        }
    }

    async fn run<S>(
        &mut self,
        ws_stream: tokio_tungstenite::WebSocketStream<S>,
    ) -> Result<(), LarkError>
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    {
        let (write, mut read) = ws_stream.split();
        let write = Arc::new(Mutex::new(write));

        let mut ping_handle = tokio::spawn(run_ping_loop(
            Arc::clone(&write),
            Arc::clone(&self.client.ping_interval),
            self.service_id,
            self.client.channel_tag.clone(),
            self.client.log_level,
            Arc::clone(&self.client.run_control),
            self.client.write_timeout,
        ));
        let mut event_tasks = FuturesUnordered::new();
        let mut fragment_cleanup = tokio::time::interval(FRAGMENT_TTL);
        fragment_cleanup.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut ping_joined = false;
        let mut last_received = tokio::time::Instant::now();

        let result = loop {
            let next_message = read.next();
            tokio::pin!(next_message);
            let idle_window = pong_wait(self.client.ping_interval.load(Ordering::Relaxed));
            tokio::select! {
                _ = self.client.run_control.cancelled() => break Ok(()),
                _ = fragment_cleanup.tick(), if !self.frames.pending_frags.is_empty() => {
                    self.frames.pending_frags.retain(|_, entry| !entry.expired());
                }
                ping_result = &mut ping_handle => {
                    ping_joined = true;
                    if self.client.run_control.is_shutdown() {
                        break Ok(());
                    }
                    break match ping_result {
                        Ok(Ok(())) => Err(EventError::PingStopped.into()),
                        Ok(Err(error)) => Err(error),
                        Err(error) if error.is_cancelled() => Err(EventError::PingCancelled.into()),
                        Err(_) => Err(EventError::PingPanicked.into()),
                    };
                }
                event_result = event_tasks.next(), if !event_tasks.is_empty() => {
                    if let Some(Err(error)) = event_result {
                        break Err(error);
                    }
                }
                next = timeout_at(last_received + idle_window, &mut next_message) => {
                    let message = match next {
                        Err(_) => break Err(EventError::IdleTimeout(idle_window).into()),
                        Ok(None) => break Ok(()),
                        Ok(Some(Err(error))) => break Err(websocket_error(WebSocketOperation::Read, error)),
                        Ok(Some(Ok(message))) => message,
                    };
                    last_received = tokio::time::Instant::now();
                    match message {
                        Message::Binary(data) => {
                            let mut frame = match proto::Frame::decode(data.as_ref()) {
                                Ok(frame) => frame,
                                Err(_) => {
                                    if self.client.log_enabled(tracing::Level::WARN) {
                                        tracing::warn!("{}", EventError::Frame);
                                    }
                                    continue;
                                }
                            };
                            match frame.method {
                                METHOD_CONTROL => {
                                    if let Err(error) = self.frames.handle_control_frame(frame, &write).await {
                                        break Err(error);
                                    }
                                }
                                METHOD_DATA => {
                                    if let Some(payload) = self.frames.event_payload(&mut frame) {
                                        event_tasks.push(Box::pin(
                                            WsFrameHandler::handle_event_payload(
                                                self.client,
                                                frame,
                                                payload,
                                                Arc::clone(&write),
                                            ),
                                        ));
                                    }
                                }
                                _ => {
                                    if self.client.log_enabled(tracing::Level::DEBUG) {
                                        tracing::debug!("ws unknown method: {}", frame.method);
                                    }
                                }
                            }
                        }
                        Message::Close(_) => {
                            if self.client.log_enabled(tracing::Level::INFO) {
                                tracing::info!("ws server closed connection");
                            }
                            break Ok(());
                        }
                        _ => {}
                    }
                },
            }
        };

        if !ping_joined {
            if !ping_handle.is_finished() {
                ping_handle.abort();
            }
            let _ = ping_handle.await;
        }
        result
    }
}

async fn run_ping_loop<S>(
    write: Arc<Mutex<S>>,
    ping_interval: Arc<AtomicU64>,
    service_id: i32,
    channel_tag: Option<String>,
    log_level: Option<tracing::Level>,
    run_control: Arc<WsRunControl>,
    write_timeout: Duration,
) -> Result<(), LarkError>
where
    S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error>
        + Unpin
        + Send
        + 'static,
{
    loop {
        let secs = ping_interval.load(Ordering::Relaxed);
        tokio::select! {
            _ = run_control.cancelled() => return Ok(()),
            _ = sleep(Duration::from_secs(secs)) => {}
        }
        let frame = new_ping_frame(service_id, channel_tag.as_deref());
        let encoded = frame.encode_to_vec();
        let send =
            send_message_with_timeout(&write, Message::Binary(encoded.into()), write_timeout);
        tokio::pin!(send);
        let sent = tokio::select! {
            _ = run_control.cancelled() => return Ok(()),
            result = &mut send => result,
        };
        if let Err(error) = sent {
            if ws_log_enabled(log_level, tracing::Level::WARN) {
                tracing::warn!("ws ping write failed: {error}");
            }
            return Err(error);
        }
        if ws_log_enabled(log_level, tracing::Level::DEBUG) {
            tracing::debug!("ws ping sent");
        }
    }
}

impl<'a> WsFrameHandler<'a> {
    async fn handle_control_frame<S>(
        &self,
        frame: proto::Frame,
        write: &Arc<Mutex<S>>,
    ) -> Result<(), LarkError>
    where
        S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
    {
        let msg_type = get_header(&frame.headers, HEADER_TYPE).unwrap_or_default();
        match msg_type {
            MSG_TYPE_PING => {
                if self.client.log_enabled(tracing::Level::DEBUG) {
                    tracing::debug!("ws ping received, seq={}", frame.seq_id);
                }
                let pong = proto::Frame {
                    method: METHOD_CONTROL,
                    service: frame.service,
                    seq_id: frame.seq_id,
                    log_id: frame.log_id,
                    headers: vec![make_header(HEADER_TYPE, MSG_TYPE_PONG)],
                    payload_encoding: None,
                    payload_type: None,
                    payload: None,
                    log_id_new: None,
                };
                let encoded = pong.encode_to_vec();
                self.client
                    .send_message(write, Message::Binary(encoded.into()))
                    .await?;
            }
            MSG_TYPE_PONG => {
                if self.client.log_enabled(tracing::Level::DEBUG) {
                    tracing::debug!("ws pong received");
                }
                if let Some(payload) = &frame.payload
                    && !payload.is_empty()
                    && let Ok(config) = serde_json::from_slice::<ClientConfig>(payload)
                {
                    if self.client.log_enabled(tracing::Level::DEBUG) {
                        tracing::debug!("ws client config updated: {config:?}");
                    }
                    self.client.apply_config(&config);
                }
            }
            _ => {
                if self.client.log_enabled(tracing::Level::DEBUG) {
                    tracing::debug!("ws unknown control type");
                }
            }
        }

        Ok(())
    }

    #[cfg(test)]
    async fn handle_data_frame<S>(
        &mut self,
        mut frame: proto::Frame,
        write: &Arc<Mutex<S>>,
    ) -> Result<(), LarkError>
    where
        S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
    {
        let Some(payload) = self.event_payload(&mut frame) else {
            return Ok(());
        };

        Self::handle_event_payload(self.client, frame, payload, Arc::clone(write)).await
    }

    async fn handle_event_payload<S>(
        client: &WsClient,
        frame: proto::Frame,
        payload: Vec<u8>,
        write: Arc<Mutex<S>>,
    ) -> Result<(), LarkError>
    where
        S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
    {
        let start = Instant::now();
        // Match the gateway client in the Go SDK: discard only the panicking
        // dispatch, without acknowledging it or unwinding sibling handlers.
        let Ok(outcome) = AssertUnwindSafe(Self::dispatch_event(client, payload))
            .catch_unwind()
            .await
        else {
            if client.log_enabled(tracing::Level::ERROR) {
                tracing::error!("ws event handler panicked");
            }
            return Ok(());
        };
        let biz_rt = start.elapsed().as_millis().to_string();
        let response = outcome.response();

        let ack_payload = serde_json::to_vec(&AckResponse {
            code: if response.status_code == 200 {
                200
            } else {
                500
            },
            headers: None,
            data: (response.status_code == 200)
                .then(|| outcome.callback_body())
                .flatten()
                .map(|body| base64::engine::general_purpose::STANDARD.encode(body)),
        })
        .map_err(LarkError::json_encode)?;
        let mut headers = frame.headers.clone();
        headers.push(make_header(HEADER_BIZ_RT, &biz_rt));
        let ack = proto::Frame {
            seq_id: frame.seq_id,
            log_id: frame.log_id,
            service: frame.service,
            method: frame.method,
            headers,
            payload_encoding: frame.payload_encoding.clone(),
            payload_type: frame.payload_type.clone(),
            payload: Some(ack_payload),
            log_id_new: frame.log_id_new.clone(),
        };
        let encoded = ack.encode_to_vec();
        client
            .send_message(&write, Message::Binary(encoded.into()))
            .await?;

        Ok(())
    }

    fn event_payload(&mut self, frame: &mut proto::Frame) -> Option<Vec<u8>> {
        if get_header(&frame.headers, HEADER_TYPE) != Some(MSG_TYPE_EVENT) {
            return None;
        }

        let sum = get_header(&frame.headers, HEADER_SUM)
            .unwrap_or("1")
            .parse::<usize>()
            .ok()?;
        let seq = match get_header(&frame.headers, HEADER_SEQ) {
            Some(value) => value.parse::<usize>().ok()?,
            None if sum <= 1 => 0,
            None => return None,
        };
        if sum <= 1 {
            if seq != 0 {
                return None;
            }
            // A conflicting count cannot turn a pending part into a whole event.
            if !self.pending_frags.is_empty()
                && let Some(id) = get_header(&frame.headers, HEADER_MESSAGE_ID)
                && self
                    .pending_frags
                    .get(id)
                    .is_some_and(|entry| !entry.expired())
            {
                return None;
            }
            return Some(frame.payload.take().unwrap_or_default());
        }

        let id = get_header(&frame.headers, HEADER_MESSAGE_ID)?;
        if seq >= sum || id.trim().is_empty() {
            return None;
        }
        let part = frame.payload.take().filter(|bytes| !bytes.is_empty())?;
        let entry = self
            .pending_frags
            .entry(id.to_owned())
            .or_insert_with(|| FragEntry::new(sum));
        // Enforce the deadline even between periodic cleanup ticks.
        if entry.expired() {
            *entry = FragEntry::new(sum);
        }
        if entry.sum != sum {
            return None;
        }
        entry.frames.insert(seq, part);
        entry.last_update = tokio::time::Instant::now();
        if entry.frames.len() != sum {
            return None;
        }
        self.pending_frags.remove(id).map(FragEntry::assemble)
    }

    async fn dispatch_event(client: &WsClient, payload: Vec<u8>) -> crate::event::DispatchOutcome {
        use crate::event::EventReq;

        let req = EventReq {
            headers: HashMap::new(),
            body: payload,
            request_uri: String::new(),
        };
        let outcome = client.dispatcher.dispatch_for_ws(req).await;
        let response = outcome.response();

        if response.status_code != 200 && client.log_enabled(tracing::Level::WARN) {
            tracing::warn!(status = response.status_code, "event dispatch failed");
        }
        outcome
    }
}

async fn send_message_with_timeout<S>(
    write: &Arc<Mutex<S>>,
    message: Message,
    write_timeout: Duration,
) -> Result<(), LarkError>
where
    S: futures_util::Sink<Message, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    let send = async {
        let mut writer = write.lock().await;
        (*writer).send(message).await
    };
    match tokio::time::timeout(write_timeout, send).await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(websocket_error(WebSocketOperation::Write, error)),
        Err(_) => Err(EventError::WriteTimeout(write_timeout).into()),
    }
}

fn extract_ws_aud(raw_url: &str) -> Result<String, LarkError> {
    let with_scheme;
    let url = if raw_url.contains("://") {
        raw_url
    } else {
        with_scheme = format!("https://{raw_url}");
        &with_scheme
    };
    let parsed = url::Url::parse(url).map_err(|_| LarkError::invalid_parameter("domain"))?;
    parsed
        .host_str()
        .map(ToString::to_string)
        .ok_or_else(|| LarkError::invalid_parameter("domain"))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::pin::Pin;
    use std::sync::{Arc, Mutex as StdMutex};
    use std::task::{Context, Poll};

    use futures_util::Sink;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    use tokio::sync::Notify;

    use crate::event::{CardActionTriggerResponse, Toast, ToastLevel};

    struct CapturingSink(Arc<StdMutex<Vec<Message>>>);

    impl Sink<Message> for CapturingSink {
        type Error = tokio_tungstenite::tungstenite::Error;

        fn poll_ready(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn start_send(self: Pin<&mut Self>, item: Message) -> Result<(), Self::Error> {
            self.0.lock().unwrap().push(item);
            Ok(())
        }

        fn poll_flush(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn poll_close(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }
    }

    struct PendingSink;

    impl Sink<Message> for PendingSink {
        type Error = tokio_tungstenite::tungstenite::Error;

        fn poll_ready(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Result<(), Self::Error>> {
            Poll::Pending
        }

        fn start_send(self: Pin<&mut Self>, _item: Message) -> Result<(), Self::Error> {
            unreachable!("pending sink must not accept a message")
        }

        fn poll_flush(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Result<(), Self::Error>> {
            Poll::Pending
        }

        fn poll_close(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Result<(), Self::Error>> {
            Poll::Pending
        }
    }

    fn card_action_event_frame() -> proto::Frame {
        proto::Frame {
            seq_id: 7,
            log_id: 11,
            service: 42,
            method: METHOD_DATA,
            headers: vec![
                make_header(HEADER_TYPE, MSG_TYPE_EVENT),
                make_header(HEADER_SUM, "1"),
            ],
            payload: Some(
                serde_json::to_vec(&serde_json::json!({
                    "schema": "2.0",
                    "header": {
                        "event_id": "ev_trigger",
                        "event_type": "card.action.trigger",
                        "app_id": "cli_test",
                        "tenant_key": "t1",
                        "create_time": "0"
                    },
                    "event": {
                        "action": { "tag": "button", "value": {} },
                        "token": "tok",
                        "host": "lark",
                        "delivery_type": "push"
                    }
                }))
                .unwrap(),
            ),
            ..Default::default()
        }
    }

    async fn acknowledge_event(client: &WsClient, event: proto::Frame) -> serde_json::Value {
        let mut handler = WsFrameHandler {
            client,
            pending_frags: HashMap::new(),
        };
        let sent = Arc::new(StdMutex::new(Vec::new()));
        let writer = Arc::new(Mutex::new(CapturingSink(Arc::clone(&sent))));

        handler.handle_data_frame(event, &writer).await.unwrap();

        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        let Message::Binary(frame) = &sent[0] else {
            panic!("expected binary ACK frame");
        };
        let ack = proto::Frame::decode(frame.as_ref()).unwrap();
        serde_json::from_slice(ack.payload.as_deref().unwrap()).unwrap()
    }

    #[derive(Debug)]
    struct GatewayAssertion {
        audiences: Arc<StdMutex<Vec<String>>>,
        target: String,
    }

    impl crate::token::ClientAssertionProvider for GatewayAssertion {
        fn retrieve_token(
            &self,
            aud: &str,
        ) -> Pin<Box<dyn Future<Output = Result<crate::token::Token, LarkError>> + Send + '_>>
        {
            self.audiences.lock().unwrap().push(aud.into());
            let target = self.target.clone();
            Box::pin(async move {
                Ok(crate::token::Token {
                    value: "test-assertion".into(),
                    target_info: Some(crate::token::TargetInfo {
                        target_service: target,
                        target_prefix: "/proxy".into(),
                    }),
                })
            })
        }
    }

    #[tokio::test]
    async fn platform_resolver_routes_ws_bootstrap_and_user_bindings() {
        let logical_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let logical = format!(
            "http://localhost:{}",
            logical_listener.local_addr().unwrap().port()
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let gateway = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(StdMutex::new(Vec::new()));
        let captured = requests.clone();
        let server = tokio::spawn(async move {
            for _ in 0..4 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut bytes = Vec::new();
                loop {
                    let mut buf = [0; 4096];
                    let n = stream.read(&mut buf).await.unwrap();
                    assert!(n > 0, "request closed before its body arrived");
                    bytes.extend_from_slice(&buf[..n]);
                    let request = String::from_utf8_lossy(&bytes);
                    if let Some(header_end) = request.find("\r\n\r\n") {
                        let body_len = request[..header_end]
                            .lines()
                            .find_map(|line| {
                                let (name, value) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if bytes.len() >= header_end + 4 + body_len {
                            break;
                        }
                    }
                }
                captured
                    .lock()
                    .unwrap()
                    .push(String::from_utf8(bytes).unwrap());
                let body = r#"{"code":0,"msg":"ok","data":{"URL":"wss://connection.example/ws?service_id=42&signature=a%2Fb"}}"#;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
            }
        });
        let inputs = Arc::new(StdMutex::new(Vec::new()));
        let recorded = inputs.clone();
        let lark = crate::LarkClient::builder("app_id", "app_secret")
            .base_url(&logical)
            .timeout(Duration::from_secs(2))
            .platform_url_resolver(Arc::new(move |url: &str| {
                recorded.lock().unwrap().push(url.to_owned());
                Ok(format!(
                    "{gateway}/mapped{}",
                    url::Url::parse(url).unwrap().path()
                ))
            }))
            .build()
            .unwrap();
        let client = WsClient::new(lark.config().clone(), EventDispatcher::new("", ""));
        let endpoint = WsGateway { client: &client }.endpoint().await.unwrap();
        assert_eq!(
            endpoint.url,
            "wss://connection.example/ws?service_id=42&signature=a%2Fb"
        );
        client.set_connection_id(Some("device/id".into()));
        let control = client.control();
        control.attach_user("user-token").await.unwrap();
        control.detach_user("user-token").await.unwrap();

        let audiences = Arc::new(StdMutex::new(Vec::new()));
        let mut config = lark.config().clone();
        config.client_assertion_provider = Some(Arc::new(GatewayAssertion {
            audiences: audiences.clone(),
            target: logical.clone(),
        }));
        let assertion_client = WsClient::new(config, EventDispatcher::new("", ""));
        let endpoint = WsGateway {
            client: &assertion_client,
        }
        .endpoint()
        .await
        .unwrap();
        assert_eq!(
            endpoint.url,
            "wss://connection.example/ws?service_id=42&signature=a%2Fb"
        );
        server.await.unwrap();
        assert_eq!(*audiences.lock().unwrap(), vec!["localhost"]);
        assert_eq!(
            *inputs.lock().unwrap(),
            vec![
                format!("{logical}/callback/ws/endpoint"),
                format!("{logical}/open-apis/event/v1/connections/device%2Fid/bind_user"),
                format!("{logical}/open-apis/event/v1/connections/device%2Fid/unbind_user"),
                format!("{logical}/proxy/callback/ws/endpoint"),
            ]
        );
        {
            let requests = requests.lock().unwrap();
            assert!(requests[0].starts_with("POST /mapped/callback/ws/endpoint "));
            assert!(requests[0].contains(r#""AppSecret":"app_secret""#));
            for request in &requests[1..3] {
                assert!(
                    request
                        .to_ascii_lowercase()
                        .contains("authorization: bearer user-token")
                );
            }
            assert!(
                requests[1].starts_with(
                    "POST /mapped/open-apis/event/v1/connections/device%2Fid/bind_user "
                )
            );
            assert!(requests[2].starts_with(
                "POST /mapped/open-apis/event/v1/connections/device%2Fid/unbind_user "
            ));
            assert!(requests[3].starts_with("POST /mapped/proxy/callback/ws/endpoint "));
            assert!(requests[3].contains(r#""AppSecret":"""#));
            assert!(requests[3].contains(r#""ClientAssertion":"test-assertion""#));
            assert!(
                requests[3]
                    .to_ascii_lowercase()
                    .contains("x-target-service: localhost")
            );
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(10), logical_listener.accept())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn platform_resolver_failure_blocks_ws_http_requests() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let lark = crate::LarkClient::builder("app_id", "app_secret")
            .base_url(format!("http://{}", listener.local_addr().unwrap()))
            .timeout(Duration::from_secs(2))
            .platform_url_resolver(Arc::new(|_: &str| {
                Err(LarkError::invalid("route", "route denied"))
            }))
            .build()
            .unwrap();
        let client = WsClient::new(lark.config().clone(), EventDispatcher::new("", ""));
        assert!(matches!(WsGateway { client: &client }.endpoint().await,
            Err(ConnectionDisposition::Retry(LarkError::IllegalParam(ref message))) if message.field == "route"));
        client.set_connection_id(Some("device/id".into()));
        let control = client.control();
        for result in [
            control.attach_user("user-token").await,
            control.detach_user("user-token").await,
        ] {
            assert!(
                matches!(result, Err(LarkError::IllegalParam(ref message)) if message.field == "route")
            );
        }
        assert!(
            tokio::time::timeout(Duration::from_millis(10), listener.accept())
                .await
                .is_err()
        );
    }

    // ── Builder/config tests ──

    #[tokio::test]
    async fn log_level_builder_overrides_config_default() {
        let mut config = Config::new("app_id", "app_secret");
        config.log_level = Some(tracing::Level::ERROR);
        let dispatcher = EventDispatcher::new("", "");

        let client = WsClient::new(config, dispatcher).log_level(tracing::Level::DEBUG);

        assert_eq!(client.log_level, Some(tracing::Level::DEBUG));
        assert!(client.log_enabled(tracing::Level::INFO));
        assert!(client.log_enabled(tracing::Level::DEBUG));
        assert!(!client.log_enabled(tracing::Level::TRACE));
    }

    #[tokio::test]
    async fn websocket_write_timeout_bounds_stalled_writers() {
        let write = Arc::new(Mutex::new(PendingSink));
        let error = send_message_with_timeout(
            &write,
            Message::Binary(vec![1].into()),
            Duration::from_millis(5),
        )
        .await
        .unwrap_err();

        assert!(matches!(error.event(), Some(EventError::WriteTimeout(_))));
        assert!(error.is_timeout());
    }

    #[test]
    fn pong_wait_matches_the_upstream_liveness_window() {
        assert_eq!(pong_wait(15), Duration::from_secs(35));
    }

    #[tokio::test]
    async fn ping_loop_returns_a_stalled_write_error() {
        let error = tokio::time::timeout(
            Duration::from_secs(1),
            run_ping_loop(
                Arc::new(Mutex::new(PendingSink)),
                Arc::new(AtomicU64::new(0)),
                42,
                None,
                None,
                Arc::new(WsRunControl::new()),
                Duration::from_millis(5),
            ),
        )
        .await
        .expect("ping loop should not hang")
        .expect_err("stalled write must fail the ping loop");

        assert!(matches!(error.event(), Some(EventError::WriteTimeout(_))));
        assert!(error.is_timeout());
    }

    #[tokio::test]
    async fn websocket_connector_builder_replaces_the_default_dialer() {
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .websocket_connector(|_| async {
            Err(tokio_tungstenite::tungstenite::Error::ConnectionClosed)
        });

        assert!(matches!(
            (client.websocket_connector)("wss://example.test".into(), HashMap::new()).await,
            Err(tokio_tungstenite::tungstenite::Error::ConnectionClosed)
        ));
    }

    #[test]
    fn token_provider_redaction_retains_status_and_error_categories() {
        for status in [429, 503] {
            let error = LarkError::from(crate::TransportError::Status {
                status,
                code: Some(123),
                log_id: Some("invalid secret".into()),
                request_id: None,
            })
            .redact_provider(TokenError::Provider);
            assert_eq!(error.status(), Some(status));
            assert_eq!(error.api_code(), Some(123));
            assert_eq!(error.is_rate_limited(), status == 429);
            assert!(!format!("{error:?} {error}").contains("secret"));
        }
        let rejected = LarkError::OAuthTokenRejected {
            reason: crate::OAuthRejection::InvalidGrant,
            code: Some(123),
            status: Some(400),
            log_id: Some("invalid secret".into()),
        }
        .redact_provider(TokenError::Provider);
        assert_eq!(rejected.api_code(), Some(123));
        assert_eq!(
            rejected.oauth_rejection(),
            Some(crate::OAuthRejection::InvalidGrant)
        );
        assert!(!format!("{rejected:?} {rejected}").contains("secret"));
    }

    #[test]
    fn trusted_channel_builders_omit_empty_configuration() {
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .channel_tag("")
        .websocket_query_params(HashMap::from([(String::new(), "ignored".into())]));

        assert_eq!(client.channel_tag, None);
        assert!(client.websocket_query_params.is_empty());
    }

    #[test]
    fn connection_host_replaces_only_the_authority() {
        let replaced = replace_connection_host(
            "wss://gateway.example/ws?service_id=42&ticket=secret",
            Some("proxy.example:8443"),
        )
        .unwrap();

        assert_eq!(
            replaced,
            "wss://proxy.example:8443/ws?service_id=42&ticket=secret"
        );
    }

    #[test]
    fn connection_configuration_rejects_reserved_headers_and_invalid_hosts() {
        assert!(validate_connection_host("https://proxy.example").is_err());
        assert!(validate_connection_host("proxy.example/path").is_err());
        assert!(
            validate_connection_headers(&HashMap::from([(
                "Sec-WebSocket-Protocol".to_string(),
                "events".to_string(),
            )]))
            .is_err()
        );
        assert!(
            validate_connection_headers(&HashMap::from([(
                "X-Route".to_string(),
                "events".to_string(),
            )]))
            .is_ok()
        );
    }

    #[test]
    fn connection_configuration_is_separate_from_bootstrap_headers() {
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .headers(HashMap::from([(
            "X-Bootstrap".to_string(),
            "yes".to_string(),
        )]))
        .connection_headers(HashMap::from([(
            "X-Handshake".to_string(),
            "yes".to_string(),
        )]))
        .connection_host("proxy.example:443");

        assert_eq!(client.headers.get("X-Bootstrap"), Some(&"yes".to_string()));
        assert_eq!(
            client.connection_headers.get("X-Handshake"),
            Some(&"yes".to_string())
        );
        assert_eq!(client.connection_host.as_deref(), Some("proxy.example:443"));
    }

    #[tokio::test]
    async fn invalid_connection_configuration_skips_bootstrap_request() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{address}"))
        .connection_headers(HashMap::from([(
            "Host".to_string(),
            "gateway.example".to_string(),
        )]));

        let result = client.start().await;

        assert!(result.is_err());
        assert!(
            tokio::time::timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn get_ws_url_uses_custom_domain() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let request = Arc::new(StdMutex::new(String::new()));
        let captured = Arc::clone(&request);

        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = stream.read(&mut buf).await.unwrap();
            *captured.lock().unwrap() = String::from_utf8_lossy(&buf[..n]).into_owned();

            let body = r#"{"code":0,"msg":"ok","data":{"URL":"wss://example.test/ws?service_id=42","ClientConfig":{"PingInterval":15,"ReconnectCount":2,"ReconnectInterval":16,"ReconnectNonce":7}}}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        });

        let config = Config::new("app_id", "app_secret");
        let dispatcher = EventDispatcher::new("", "");
        let client = WsClient::new(config, dispatcher)
            .domain(format!("http://{addr}/"))
            .channel_tag("trusted_channel")
            .websocket_query_params(HashMap::from([
                ("service_id".into(), "99".into()),
                ("extra".into(), "value with spaces".into()),
                (String::new(), "ignored".into()),
            ]));

        let endpoint = WsGateway { client: &client }.endpoint().await.unwrap();
        handle.await.unwrap();

        let url = url::Url::parse(&endpoint.url).unwrap();
        assert_eq!(
            url.query_pairs()
                .find(|(key, _)| key == "service_id")
                .unwrap()
                .1,
            "99"
        );
        assert_eq!(
            url.query_pairs().find(|(key, _)| key == "extra").unwrap().1,
            "value with spaces"
        );
        assert_eq!(endpoint.service_id, 99);
        assert_eq!(client.ping_interval.load(Ordering::Relaxed), 15);
        assert_eq!(client.reconnect_count.load(Ordering::Relaxed), 2);
        assert_eq!(client.reconnect_interval.load(Ordering::Relaxed), 16);
        assert_eq!(client.reconnect_nonce.load(Ordering::Relaxed), 7);

        let request = request.lock().unwrap();
        assert!(request.starts_with("POST /callback/ws/endpoint HTTP/1.1"));
        assert!(request.contains(r#""AppID":"app_id""#));
        assert!(request.contains(r#""AppSecret":"app_secret""#));
        assert!(request.contains(r#""ChannelTag":"trusted_channel""#));
    }

    #[test]
    fn ping_frames_include_non_empty_channel_tags_only() {
        let tagged = new_ping_frame(42, Some("trusted_channel"));
        assert_eq!(
            get_header(&tagged.headers, HEADER_CHANNEL_TAG),
            Some("trusted_channel")
        );

        let untagged = new_ping_frame(42, Some(""));
        assert_eq!(get_header(&untagged.headers, HEADER_CHANNEL_TAG), None);
    }

    #[tokio::test]
    async fn control_close_stops_a_reconnect_delay_and_waits_for_completion() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);

        let reconnecting = Arc::new(Notify::new());
        let observed_reconnect = Arc::clone(&reconnecting);
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{addr}"))
        .on_reconnecting(move || observed_reconnect.notify_one());
        let control = client.control();
        let start = tokio::spawn(client.start());

        tokio::time::timeout(Duration::from_secs(1), reconnecting.notified())
            .await
            .unwrap();
        control.close_and_wait().await;
        assert!(
            tokio::time::timeout(Duration::from_secs(1), start)
                .await
                .unwrap()
                .unwrap()
                .is_ok()
        );
    }

    #[tokio::test]
    async fn silent_peer_enters_the_reconnect_lifecycle() {
        let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws_addr = ws_listener.local_addr().unwrap();
        let (connected_tx, connected_rx) = tokio::sync::oneshot::channel();
        let ws_handle = tokio::spawn(async move {
            let (stream, _) = ws_listener.accept().await.unwrap();
            let mut stream = tokio_tungstenite::accept_async(stream).await.unwrap();
            connected_tx.send(()).unwrap();
            // Read client pings but deliberately send no frames back. This
            // models a peer that remains TCP-connected while its inbound path
            // has gone silent.
            while stream.next().await.is_some() {}
        });

        let bootstrap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bootstrap_addr = bootstrap_listener.local_addr().unwrap();
        let bootstrap_handle = tokio::spawn(async move {
            let (mut stream, _) = bootstrap_listener.accept().await.unwrap();
            let mut first_byte = [0; 1];
            stream.read_exact(&mut first_byte).await.unwrap();
            let body = format!(r#"{{"code":0,"data":{{"URL":"ws://{ws_addr}/?service_id=42"}}}}"#);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        });

        let reconnecting = Arc::new(Notify::new());
        let observed_reconnect = Arc::clone(&reconnecting);
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{bootstrap_addr}"))
        .on_reconnecting(move || observed_reconnect.notify_one());
        client.ping_interval.store(1, Ordering::Relaxed);
        let control = client.control();
        let start = tokio::spawn(client.start());

        connected_rx.await.unwrap();
        tokio::time::timeout(Duration::from_secs(9), reconnecting.notified())
            .await
            .expect("silent peer should trigger a reconnect attempt");
        control.close_and_wait().await;

        assert!(start.await.unwrap().is_ok());
        ws_handle.await.unwrap();
        bootstrap_handle.await.unwrap();
    }

    #[tokio::test]
    async fn silent_peer_reconnects_while_event_handler_is_pending() {
        let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws_addr = ws_listener.local_addr().unwrap();
        let (connected_tx, connected_rx) = tokio::sync::oneshot::channel();
        let ws_handle = tokio::spawn(async move {
            let (stream, _) = ws_listener.accept().await.unwrap();
            let mut stream = tokio_tungstenite::accept_async(stream).await.unwrap();
            stream
                .send(Message::Binary(
                    card_action_event_frame().encode_to_vec().into(),
                ))
                .await
                .unwrap();
            connected_tx.send(()).unwrap();
            while stream.next().await.is_some() {}
        });

        let bootstrap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bootstrap_addr = bootstrap_listener.local_addr().unwrap();
        let bootstrap_handle = tokio::spawn(async move {
            let (mut stream, _) = bootstrap_listener.accept().await.unwrap();
            let mut first_byte = [0; 1];
            stream.read_exact(&mut first_byte).await.unwrap();
            let body = format!(r#"{{"code":0,"data":{{"URL":"ws://{ws_addr}/?service_id=42"}}}}"#);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        });

        let handler_started = Arc::new(Notify::new());
        let observed_handler = Arc::clone(&handler_started);
        let reconnecting = Arc::new(Notify::new());
        let observed_reconnect = Arc::clone(&reconnecting);
        let dispatcher = EventDispatcher::new("", "").on_event("card.action.trigger", move |_| {
            let observed_handler = Arc::clone(&observed_handler);
            async move {
                observed_handler.notify_one();
                std::future::pending::<Result<(), LarkError>>().await
            }
        });
        let client = WsClient::new(Config::new("app_id", "app_secret"), dispatcher)
            .domain(format!("http://{bootstrap_addr}"))
            .on_reconnecting(move || observed_reconnect.notify_one());
        client.ping_interval.store(1, Ordering::Relaxed);
        let control = client.control();
        let start = tokio::spawn(client.start());

        connected_rx.await.unwrap();
        tokio::time::timeout(Duration::from_secs(1), handler_started.notified())
            .await
            .expect("event handler should start");
        tokio::time::timeout(Duration::from_secs(9), reconnecting.notified())
            .await
            .expect("silent peer should reconnect despite a pending event handler");
        control.close_and_wait().await;

        assert!(start.await.unwrap().is_ok());
        ws_handle.await.unwrap();
        bootstrap_handle.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn only_inbound_frames_extend_the_receive_deadline() {
        use tokio_tungstenite::{WebSocketStream, tungstenite::protocol::Role};

        for (send_pong, expected_secs) in [(false, 7), (true, 11)] {
            let (local, remote) = tokio::io::duplex(16 * 1024);
            let stream = WebSocketStream::from_raw_socket(local, Role::Client, None).await;
            let mut peer = WebSocketStream::from_raw_socket(remote, Role::Server, None).await;
            peer.send(Message::Binary(
                card_action_event_frame().encode_to_vec().into(),
            ))
            .await
            .unwrap();

            // Expiring an abandoned message must not extend the receive deadline.
            let partial = fragment("partial", "2", "0", b"first");
            peer.send(Message::Binary(partial.encode_to_vec().into()))
                .await
                .unwrap();

            let completed = Arc::new(AtomicBool::new(false));
            let observed = completed.clone();
            let dispatcher =
                EventDispatcher::new("", "").on_event("card.action.trigger", move |_| {
                    let observed = observed.clone();
                    async move {
                        sleep(Duration::from_secs(4)).await;
                        observed.store(true, Ordering::Relaxed);
                        Ok(())
                    }
                });
            let client = WsClient::new(Config::new("app_id", "app_secret"), dispatcher);
            client.ping_interval.store(1, Ordering::Relaxed);
            let mut session = WsSession::new(&client, 42);
            let start = tokio::time::Instant::now();
            let (result, ()) = tokio::join!(
                tokio::time::timeout(Duration::from_secs(14), session.run(stream)),
                async {
                    if send_pong {
                        sleep(Duration::from_secs(4)).await;
                        peer.send(Message::Pong(Default::default())).await.unwrap();
                    }
                }
            );
            assert!(completed.load(Ordering::Relaxed));
            assert!(matches!(
                result.unwrap(),
                Err(LarkError::Event(EventError::IdleTimeout(_)))
            ));
            assert_eq!(start.elapsed(), Duration::from_secs(expected_secs));
            assert!(session.frames.pending_frags.is_empty());
        }
    }

    #[tokio::test]
    async fn stalled_ping_write_enters_the_reconnect_lifecycle() {
        let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws_addr = ws_listener.local_addr().unwrap();
        let (connected_tx, connected_rx) = tokio::sync::oneshot::channel();
        let ws_handle = tokio::spawn(async move {
            let (stream, _) = ws_listener.accept().await.unwrap();
            let _stream = tokio_tungstenite::accept_async(stream).await.unwrap();
            connected_tx.send(()).unwrap();
            // Keep the receive window closed so zero-interval pings eventually
            // block in the client's bounded writer.
            tokio::time::sleep(Duration::from_secs(30)).await;
        });

        let bootstrap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bootstrap_addr = bootstrap_listener.local_addr().unwrap();
        let bootstrap_handle = tokio::spawn(async move {
            let (mut stream, _) = bootstrap_listener.accept().await.unwrap();
            let mut first_byte = [0; 1];
            stream.read_exact(&mut first_byte).await.unwrap();
            let body = format!(r#"{{"code":0,"data":{{"URL":"ws://{ws_addr}/?service_id=42"}}}}"#);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        });

        let last_error = Arc::new(StdMutex::new(None));
        let observed_error = Arc::clone(&last_error);
        let reconnecting = Arc::new(Notify::new());
        let observed_reconnect = Arc::clone(&reconnecting);
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{bootstrap_addr}"))
        // A large but valid trusted-channel tag fills the peer's closed receive
        // window quickly, making the scheduled ping write deterministically stall.
        .channel_tag("x".repeat(128 * 1024))
        .write_timeout(Duration::from_millis(20))
        .on_error(move |error| *observed_error.lock().unwrap() = Some(error.to_string()))
        .on_reconnecting(move || observed_reconnect.notify_one());
        client.ping_interval.store(0, Ordering::Relaxed);
        let control = client.control();
        let start = tokio::spawn(client.start());

        connected_rx.await.unwrap();
        tokio::time::timeout(Duration::from_secs(12), reconnecting.notified())
            .await
            .expect("stalled ping write should trigger a reconnect attempt");
        assert!(
            last_error
                .lock()
                .unwrap()
                .as_deref()
                .is_some_and(|error| error.contains("ws write timed out"))
        );
        control.close_and_wait().await;

        assert!(start.await.unwrap().is_ok());
        ws_handle.abort();
        let _ = ws_handle.await;
        bootstrap_handle.await.unwrap();
    }

    #[tokio::test]
    async fn control_close_before_start_is_a_noop() {
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        );
        let control = client.control();

        control.close_and_wait().await;

        assert!(!control.run_control.is_shutdown());
        assert!(!control.run_control.is_running());
    }

    #[tokio::test]
    async fn control_close_cancels_a_stalled_bootstrap_request() {
        let bootstrap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bootstrap_addr = bootstrap_listener.local_addr().unwrap();
        let (bootstrap_started_tx, bootstrap_started_rx) = tokio::sync::oneshot::channel();
        let bootstrap_handle = tokio::spawn(async move {
            let (mut stream, _) = bootstrap_listener.accept().await.unwrap();
            let mut first_byte = [0; 1];
            stream.read_exact(&mut first_byte).await.unwrap();
            bootstrap_started_tx.send(()).unwrap();

            let mut buffer = [0; 1];
            let _ = tokio::time::timeout(Duration::from_secs(1), stream.read(&mut buffer)).await;
        });

        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{bootstrap_addr}"));
        let control = client.control();
        let start = tokio::spawn(client.start());

        bootstrap_started_rx.await.unwrap();
        tokio::time::timeout(Duration::from_secs(1), control.close_and_wait())
            .await
            .unwrap();

        assert!(start.await.unwrap().is_ok());
        bootstrap_handle.await.unwrap();
    }

    #[tokio::test]
    async fn control_close_clears_connection_and_runs_disconnect_callback() {
        let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws_addr = ws_listener.local_addr().unwrap();
        let (connected_tx, connected_rx) = tokio::sync::oneshot::channel();
        let ws_handle = tokio::spawn(async move {
            let (stream, _) = ws_listener.accept().await.unwrap();
            let mut stream = tokio_tungstenite::accept_async(stream).await.unwrap();
            connected_tx.send(()).unwrap();
            let _ = stream.next().await;
        });

        let bootstrap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bootstrap_addr = bootstrap_listener.local_addr().unwrap();
        let bootstrap_handle = tokio::spawn(async move {
            let (mut stream, _) = bootstrap_listener.accept().await.unwrap();
            let mut first_byte = [0; 1];
            stream.read_exact(&mut first_byte).await.unwrap();
            let body = format!(
                r#"{{"code":0,"data":{{"URL":"ws://{ws_addr}/?service_id=42&device_id=device%2Fid"}}}}"#
            );
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        });

        let disconnected = Arc::new(Notify::new());
        let observed_disconnection = Arc::clone(&disconnected);
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{bootstrap_addr}"))
        .auto_reconnect(false)
        .on_disconnected(move || observed_disconnection.notify_one());
        let control = client.control();
        let start = tokio::spawn(client.start());

        connected_rx.await.unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while control.connection_id().as_deref() != Some("device/id") {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();

        control.close_and_wait().await;

        assert!(start.await.unwrap().is_ok());
        tokio::time::timeout(Duration::from_secs(1), disconnected.notified())
            .await
            .unwrap();
        assert_eq!(control.connection_id(), None);
        ws_handle.await.unwrap();
        bootstrap_handle.await.unwrap();
    }

    #[tokio::test]
    async fn control_tracks_handshake_connection_and_disconnect() {
        let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws_addr = ws_listener.local_addr().unwrap();
        let (connected_tx, connected_rx) = tokio::sync::oneshot::channel();
        let (close_tx, close_rx) = tokio::sync::oneshot::channel();
        let ws_handle = tokio::spawn(async move {
            let (stream, _) = ws_listener.accept().await.unwrap();
            let mut stream = tokio_tungstenite::accept_async(stream).await.unwrap();
            connected_tx.send(()).unwrap();
            close_rx.await.unwrap();
            stream.close(None).await.unwrap();
        });

        let bootstrap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bootstrap_addr = bootstrap_listener.local_addr().unwrap();
        let bootstrap_handle = tokio::spawn(async move {
            let (mut stream, _) = bootstrap_listener.accept().await.unwrap();
            let mut first_byte = [0; 1];
            stream.read_exact(&mut first_byte).await.unwrap();
            let body = format!(
                r#"{{"code":0,"data":{{"URL":"ws://{ws_addr}/?service_id=42&device_id=device%2Fid"}}}}"#
            );
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        });

        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{bootstrap_addr}"))
        .auto_reconnect(false);
        let control = client.control();
        let start = tokio::spawn(client.start());

        connected_rx.await.unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while control.connection_id().as_deref() != Some("device/id") {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        close_tx.send(()).unwrap();
        start.await.unwrap().unwrap();
        ws_handle.await.unwrap();
        bootstrap_handle.await.unwrap();
        assert_eq!(control.connection_id(), None);
    }

    #[tokio::test]
    async fn control_replaces_connection_id_after_reconnect() {
        let ws_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws_addr = ws_listener.local_addr().unwrap();
        let (first_connected_tx, first_connected_rx) = tokio::sync::oneshot::channel();
        let (second_connected_tx, second_connected_rx) = tokio::sync::oneshot::channel();
        let (first_close_tx, first_close_rx) = tokio::sync::oneshot::channel();
        let (second_close_tx, second_close_rx) = tokio::sync::oneshot::channel();
        let ws_handle = tokio::spawn(async move {
            let (stream, _) = ws_listener.accept().await.unwrap();
            let mut stream = tokio_tungstenite::accept_async(stream).await.unwrap();
            first_connected_tx.send(()).unwrap();
            first_close_rx.await.unwrap();
            stream.close(None).await.unwrap();

            let (stream, _) = ws_listener.accept().await.unwrap();
            let mut stream = tokio_tungstenite::accept_async(stream).await.unwrap();
            second_connected_tx.send(()).unwrap();
            second_close_rx.await.unwrap();
            stream.close(None).await.unwrap();
        });

        let bootstrap_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let bootstrap_addr = bootstrap_listener.local_addr().unwrap();
        let bootstrap_handle = tokio::spawn(async move {
            for device_id in ["first%2Fid", "second%2Fid"] {
                let (mut stream, _) = bootstrap_listener.accept().await.unwrap();
                let mut first_byte = [0; 1];
                stream.read_exact(&mut first_byte).await.unwrap();
                let body = format!(
                    r#"{{"code":0,"data":{{"URL":"ws://{ws_addr}/?service_id=42&device_id={device_id}"}}}}"#
                );
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
            }
        });

        let client = Arc::new(
            WsClient::new(
                Config::new("app_id", "app_secret"),
                EventDispatcher::new("", ""),
            )
            .domain(format!("http://{bootstrap_addr}")),
        );
        let control = client.control();

        let first_run = {
            let client = Arc::clone(&client);
            tokio::spawn(async move { client.run_once(false).await })
        };
        first_connected_rx.await.unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while control.connection_id().as_deref() != Some("first/id") {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        first_close_tx.send(()).unwrap();
        first_run.await.unwrap().unwrap();
        assert_eq!(control.connection_id(), None);

        let second_run = {
            let client = Arc::clone(&client);
            tokio::spawn(async move { client.run_once(true).await })
        };
        second_connected_rx.await.unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while control.connection_id().as_deref() != Some("second/id") {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        second_close_tx.send(()).unwrap();
        second_run.await.unwrap().unwrap();
        ws_handle.await.unwrap();
        bootstrap_handle.await.unwrap();
        assert_eq!(control.connection_id(), None);
    }

    #[tokio::test]
    async fn user_binding_uses_current_connection_and_channel_configuration() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(StdMutex::new(Vec::new()));
        let captured = Arc::clone(&requests);
        let handle = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut buf = [0; 4096];
                let n = stream.read(&mut buf).await.unwrap();
                captured
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf[..n]).into_owned());
                let body = r#"{"code":0,"msg":"ok"}"#;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).await.unwrap();
                stream.shutdown().await.unwrap();
            }
        });

        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{addr}"))
        .headers(HashMap::from([
            ("X-Tt-Env".into(), "boe".into()),
            ("Authorization".into(), "Bearer custom-token".into()),
            ("Content-Type".into(), "text/plain".into()),
            ("locale".into(), "en".into()),
        ]))
        .channel_tag("trusted_channel");
        let control = client.control();
        client.set_connection_id(Some("device/id".into()));

        control.attach_user("user-token").await.unwrap();
        control.detach_user("user-token").await.unwrap();
        handle.await.unwrap();

        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(
            requests[0]
                .starts_with("POST /open-apis/event/v1/connections/device%2Fid/bind_user HTTP/1.1")
        );
        assert!(
            requests[1].starts_with(
                "POST /open-apis/event/v1/connections/device%2Fid/unbind_user HTTP/1.1"
            )
        );
        for request in requests.iter() {
            let request_lowercase = request.to_ascii_lowercase();
            assert!(request_lowercase.contains("authorization: bearer user-token"));
            assert!(request_lowercase.contains("x-tt-env: boe"));
            assert!(request_lowercase.contains("content-type: application/json"));
            assert!(request_lowercase.contains("locale: zh"));
            assert!(!request_lowercase.contains("authorization: bearer custom-token"));
            assert!(!request_lowercase.contains("content-type: text/plain"));
            assert!(request.contains(r#""channel_tag":"trusted_channel""#));
        }
    }

    #[tokio::test]
    async fn user_binding_maps_nonzero_api_codes() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut first_byte = [0; 1];
            stream.read_exact(&mut first_byte).await.unwrap();
            let body = r#"{"code":1,"msg":"system busy"}"#;
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        });

        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{addr}"));
        let control = client.control();
        client.set_connection_id(Some("device".into()));

        let err = control.attach_user("user-token").await.unwrap_err();
        handle.await.unwrap();
        assert!(err.api_code() == Some(1) && !format!("{err:?} {err}").contains("system busy"));
    }

    #[tokio::test]
    async fn user_binding_maps_http_errors_before_decoding_the_body() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut first_byte = [0; 1];
            stream.read_exact(&mut first_byte).await.unwrap();
            let body = "<html>bad gateway</html>";
            let response = format!(
                "HTTP/1.1 502 Bad Gateway\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            stream.shutdown().await.unwrap();
        });

        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        )
        .domain(format!("http://{addr}"));
        let control = client.control();
        client.set_connection_id(Some("device".into()));

        let err = control.attach_user("user-token").await.unwrap_err();
        handle.await.unwrap();
        assert!(err.status() == Some(502));
    }

    #[tokio::test]
    async fn user_binding_rejects_missing_token_and_unready_connection() {
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        );
        let control = client.control();

        let err = control.attach_user("").await.unwrap_err();
        assert!(
            matches!(err, LarkError::IllegalParam(message) if message.field == "user_access_token")
        );
        let err = control.attach_user("user-token").await.unwrap_err();
        assert!(matches!(err, LarkError::IllegalParam(message) if message.field == "connection"));
    }

    // ── Protobuf frame encode/decode roundtrip ──

    #[test]
    fn frame_encode_decode_roundtrip_all_fields() {
        let frame = proto::Frame {
            seq_id: 1,
            log_id: 100,
            service: 42,
            method: METHOD_DATA,
            headers: vec![
                make_header(HEADER_TYPE, MSG_TYPE_EVENT),
                make_header(HEADER_SUM, "1"),
            ],
            payload_encoding: Some("json".into()),
            payload_type: Some("event".into()),
            payload: Some(b"hello world".to_vec()),
            log_id_new: Some("new-log-id".into()),
        };
        let encoded = frame.encode_to_vec();
        let decoded = proto::Frame::decode(encoded.as_slice()).unwrap();

        assert_eq!(decoded.seq_id, 1);
        assert_eq!(decoded.log_id, 100);
        assert_eq!(decoded.service, 42);
        assert_eq!(decoded.method, METHOD_DATA);
        assert_eq!(decoded.headers.len(), 2);
        assert_eq!(
            get_header(&decoded.headers, HEADER_TYPE),
            Some(MSG_TYPE_EVENT)
        );
        assert_eq!(get_header(&decoded.headers, HEADER_SUM), Some("1"));
        assert_eq!(decoded.payload_encoding.as_deref(), Some("json"));
        assert_eq!(decoded.payload_type.as_deref(), Some("event"));
        assert_eq!(decoded.payload.as_deref(), Some(b"hello world".as_slice()));
        assert_eq!(decoded.log_id_new.as_deref(), Some("new-log-id"));
    }

    #[test]
    fn frame_encode_decode_minimal_control_frame() {
        let frame = proto::Frame {
            seq_id: 0,
            log_id: 0,
            service: 1,
            method: METHOD_CONTROL,
            headers: vec![make_header(HEADER_TYPE, MSG_TYPE_PING)],
            payload_encoding: None,
            payload_type: None,
            payload: None,
            log_id_new: None,
        };
        let encoded = frame.encode_to_vec();
        assert!(!encoded.is_empty());

        let decoded = proto::Frame::decode(encoded.as_slice()).unwrap();
        assert_eq!(decoded.method, METHOD_CONTROL);
        assert_eq!(decoded.seq_id, 0);
        assert!(decoded.payload.is_none());
        assert_eq!(
            get_header(&decoded.headers, HEADER_TYPE),
            Some(MSG_TYPE_PING)
        );
    }

    #[tokio::test]
    async fn frame_handler_acknowledges_typed_callback_responses() {
        let provider_calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let observed = provider_calls.clone();
        let dispatcher = EventDispatcher::new("http-token", "http-encrypt-key")
            .with_webhook_credentials_provider(Arc::new(move || {
                observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Err(crate::WebhookCredentialsError)
            }))
            .on_card_action_trigger(|_| async {
                Ok(CardActionTriggerResponse {
                    toast: Some(Toast::new("Proposal accepted")?.level(ToastLevel::Success)),
                    card: None,
                })
            });
        let client = WsClient::new(Config::new("app_id", "app_secret"), dispatcher);
        let ack_payload = acknowledge_event(&client, card_action_event_frame()).await;
        assert_eq!(ack_payload["code"], 200);
        let callback_body = base64::engine::general_purpose::STANDARD
            .decode(ack_payload["data"].as_str().expect("callback ACK data"))
            .unwrap();
        let callback_body: serde_json::Value = serde_json::from_slice(&callback_body).unwrap();
        assert_eq!(callback_body["toast"]["type"], "success");
        assert_eq!(callback_body["toast"]["content"], "Proposal accepted");
        assert_eq!(provider_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn frame_handler_omits_data_for_ordinary_events() {
        let dispatcher = EventDispatcher::new("http-token", "http-encrypt-key")
            .on_event("card.action.trigger", |_| async { Ok(()) });
        let client = WsClient::new(Config::new("app_id", "app_secret"), dispatcher);

        let ack_payload = acknowledge_event(&client, card_action_event_frame()).await;

        assert_eq!(ack_payload, serde_json::json!({ "code": 200 }));
    }

    #[tokio::test]
    async fn frame_handler_omits_data_when_callback_fails() {
        let dispatcher = EventDispatcher::new("", "")
            .skip_sign_verify()
            .on_card_action_trigger(|_| async {
                Err::<CardActionTriggerResponse, _>(LarkError::Event(EventError::Handler))
            });
        let client = WsClient::new(Config::new("app_id", "app_secret"), dispatcher);

        let ack_payload = acknowledge_event(&client, card_action_event_frame()).await;

        assert_eq!(ack_payload, serde_json::json!({ "code": 500 }));
    }

    #[tokio::test(start_paused = true)]
    async fn frame_handler_cancels_slow_card_actions_with_a_failure_ack() {
        let dispatcher = EventDispatcher::new("", "").on_card_action_trigger(|_| async {
            std::future::pending::<()>().await;
            Ok(crate::CardActionTriggerResponse::acknowledge())
        });
        let client = WsClient::new(Config::new("app_id", "app_secret"), dispatcher);
        let start = tokio::time::Instant::now();
        let response = acknowledge_event(&client, card_action_event_frame()).await;
        assert_eq!(response, serde_json::json!({"code":500}));
        assert_eq!(start.elapsed(), Duration::from_secs(3));
    }

    #[tokio::test]
    async fn frame_handler_omits_ack_after_a_typed_card_action_panics() {
        let dispatcher = EventDispatcher::new("", "").on_card_action_trigger(|_| async {
            tokio::task::yield_now().await;
            panic!("private card callback panic")
        });
        let client = WsClient::new(Config::new("app_id", "app_secret"), dispatcher);
        let mut handler = WsFrameHandler {
            client: &client,
            pending_frags: HashMap::new(),
        };
        let sent = Arc::new(StdMutex::new(Vec::new()));
        let writer = Arc::new(Mutex::new(CapturingSink(Arc::clone(&sent))));
        handler
            .handle_data_frame(card_action_event_frame(), &writer)
            .await
            .unwrap();
        assert!(sent.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn frame_handler_decodes_the_same_action_and_form_as_http() {
        let dispatcher =
            EventDispatcher::new("", "").on_card_action_trigger(|request| async move {
                let action = request.action.unwrap();
                let value: serde_json::Value = action.decode_value()?;
                let form: serde_json::Value = action.decode_form()?;
                assert_eq!(value["issue"], 7);
                assert_eq!(form["labels"], serde_json::json!(["urgent", "review"]));
                assert_eq!(action.checked()?, Some(false));
                assert_eq!(request.event_id.as_deref(), Some("ev_trigger"));
                Ok(crate::CardActionTriggerResponse::acknowledge())
            });
        let client = WsClient::new(Config::new("app_id", "app_secret"), dispatcher);
        let mut frame = card_action_event_frame();
        let mut envelope: serde_json::Value =
            serde_json::from_slice(frame.payload.as_deref().unwrap()).unwrap();
        envelope["event"] = serde_json::from_str(include_str!(
            "../tests/fixtures/card_protocol/card_callbacks/action_form.json"
        ))
        .unwrap();
        frame.payload = Some(serde_json::to_vec(&envelope).unwrap());
        let response = acknowledge_event(&client, frame).await;
        assert_eq!(response["code"], 200);
        let data = base64::engine::general_purpose::STANDARD
            .decode(response["data"].as_str().unwrap())
            .unwrap();
        assert_eq!(data, b"{}");
    }

    // ── Fragment reassembly ──

    fn fragment(id: &str, sum: &str, seq: &str, payload: &[u8]) -> proto::Frame {
        proto::Frame {
            method: METHOD_DATA,
            headers: vec![
                make_header(HEADER_TYPE, MSG_TYPE_EVENT),
                make_header(HEADER_SUM, sum),
                make_header(HEADER_SEQ, seq),
                make_header(HEADER_MESSAGE_ID, id),
            ],
            payload: Some(payload.to_vec()),
            ..Default::default()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn fragments_expire_after_five_seconds_without_a_valid_part() {
        let client = WsClient::new(Config::new("app", "secret"), EventDispatcher::new("", ""));
        let mut session = WsSession::new(&client, 42);
        let frames = &mut session.frames;
        assert_eq!(
            frames.event_payload(&mut fragment("slow", "3", "2", b"C")),
            None
        );
        assert_eq!(
            frames.event_payload(&mut fragment("idle", "2", "0", b"old")),
            None
        );
        tokio::time::advance(Duration::from_secs(4)).await;
        assert_eq!(
            frames.event_payload(&mut fragment("slow", "3", "0", b"A")),
            None
        );
        assert_eq!(
            frames.event_payload(&mut fragment("idle", "2", "2", b"bad")),
            None
        );
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(
            frames.event_payload(&mut fragment("idle", "2", "1", b"B")),
            None
        );
        assert_eq!(
            frames.event_payload(&mut fragment("idle", "2", "0", b"new")),
            Some(b"newB".to_vec())
        );
        tokio::time::advance(Duration::from_secs(3)).await;
        assert_eq!(
            frames.event_payload(&mut fragment("slow", "3", "1", b"B")),
            Some(b"ABC".to_vec())
        );
        assert!(frames.pending_frags.is_empty());
    }

    #[test]
    fn fragments_reject_invalid_metadata_without_polluting_other_messages() {
        let client = WsClient::new(Config::new("app", "secret"), EventDispatcher::new("", ""));
        let mut session = WsSession::new(&client, 42);
        let frames = &mut session.frames;
        let mut missing_id = fragment("id", "2", "0", b"A");
        missing_id
            .headers
            .retain(|header| header.key != HEADER_MESSAGE_ID);
        let mut missing_seq = fragment("id", "2", "0", b"A");
        missing_seq
            .headers
            .retain(|header| header.key != HEADER_SEQ);
        for mut invalid in [
            missing_id,
            missing_seq,
            fragment("", "2", "0", b"A"),
            fragment(" ", "2", "1", b"B"),
            fragment("id", "bad", "0", b"A"),
            fragment("id", "2", "bad", b"A"),
            fragment("id", "2", "-1", b"A"),
            fragment("id", "2", "2", b"A"),
        ] {
            assert_eq!(frames.event_payload(&mut invalid), None);
            assert!(frames.pending_frags.is_empty());
        }
        assert_eq!(
            frames.event_payload(&mut fragment("id", "2", "0", b"stale")),
            None
        );
        assert_eq!(
            frames.event_payload(&mut fragment("id", "3", "1", b"bad")),
            None
        );
        assert_eq!(
            frames.event_payload(&mut fragment("id", "2", "0", b"A")),
            None
        );
        assert_eq!(
            frames.event_payload(&mut fragment("id", "2", "1", b"B")),
            Some(b"AB".to_vec())
        );
        assert!(frames.pending_frags.is_empty());
    }

    #[tokio::test]
    async fn fragments_dispatch_and_ack_only_after_every_part_is_nonempty() {
        let calls = Arc::new(AtomicU64::new(0));
        let observed = Arc::clone(&calls);
        let dispatcher = EventDispatcher::new("", "").on_event("card.action.trigger", move |_| {
            observed.fetch_add(1, Ordering::Relaxed);
            async { Ok(()) }
        });
        let client = WsClient::new(Config::new("app", "secret"), dispatcher);
        let mut session = WsSession::new(&client, 42);
        let sent = Arc::new(StdMutex::new(Vec::new()));
        let writer = Arc::new(Mutex::new(CapturingSink(Arc::clone(&sent))));
        let body = card_action_event_frame().payload.unwrap();
        let (first, last) = body.split_at(body.len() / 2);
        for frame in [
            fragment("id", "2", "1", last),
            fragment("id", "2", "0", b""),
            fragment("id", "2", "1", last),
        ] {
            session
                .frames
                .handle_data_frame(frame, &writer)
                .await
                .unwrap();
            assert_eq!(calls.load(Ordering::Relaxed), 0);
            assert!(sent.lock().unwrap().is_empty());
        }
        let mut final_frame = fragment("id", "2", "0", first);
        final_frame.seq_id = 77;
        final_frame.log_id = 88;
        session
            .frames
            .handle_data_frame(final_frame, &writer)
            .await
            .unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        let sent = sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        let Message::Binary(bytes) = &sent[0] else {
            panic!("expected binary ACK")
        };
        let ack = proto::Frame::decode(bytes.as_ref()).unwrap();
        assert_eq!((ack.seq_id, ack.log_id), (77, 88));
        assert_eq!(get_header(&ack.headers, HEADER_MESSAGE_ID), Some("id"));
        assert_eq!(ack.payload.unwrap(), br#"{"code":200}"#);
    }

    #[test]
    fn fragments_cannot_change_to_single_frames_while_pending() {
        let client = WsClient::new(Config::new("app", "secret"), EventDispatcher::new("", ""));
        let mut session = WsSession::new(&client, 42);
        let frames = &mut session.frames;
        assert_eq!(
            frames.event_payload(&mut fragment("id", "2", "0", b"A")),
            None
        );
        assert_eq!(
            frames.event_payload(&mut fragment("id", "1", "0", b"bad")),
            None
        );
        assert_eq!(
            frames.event_payload(&mut fragment("other", "1", "0", b"ok")),
            Some(b"ok".to_vec())
        );
        assert_eq!(
            frames.event_payload(&mut fragment("id", "2", "1", b"B")),
            Some(b"AB".to_vec())
        );
    }

    #[test]
    fn fragments_store_only_received_parts_even_for_large_declared_counts() {
        let client = WsClient::new(Config::new("app", "secret"), EventDispatcher::new("", ""));
        let mut session = WsSession::new(&client, 42);
        let mut part = fragment("id", "100000", "99999", b"last");
        assert_eq!(session.frames.event_payload(&mut part), None);
        assert_eq!(session.frames.pending_frags["id"].frames.len(), 1);
        assert!(part.payload.is_none());
    }

    #[test]
    fn frame_handler_ignores_non_event_data_frames() {
        let client = WsClient::new(
            Config::new("app_id", "app_secret"),
            EventDispatcher::new("", ""),
        );
        let mut handler = WsFrameHandler {
            client: &client,
            pending_frags: HashMap::new(),
        };
        let mut frame = proto::Frame {
            method: METHOD_DATA,
            headers: vec![make_header(HEADER_TYPE, "card")],
            payload: Some(b"ignored".to_vec()),
            ..Default::default()
        };

        assert_eq!(handler.event_payload(&mut frame), None);
        assert!(handler.pending_frags.is_empty());
    }

    // ── Header helpers ──

    #[test]
    fn get_header_finds_value() {
        let headers = vec![make_header("type", "event"), make_header("sum", "3")];
        assert_eq!(get_header(&headers, "type"), Some("event"));
        assert_eq!(get_header(&headers, "missing"), None);
    }

    #[test]
    fn make_header_creates_correct_struct() {
        let h = make_header("key1", "val1");
        assert_eq!(h.key, "key1");
        assert_eq!(h.value, "val1");
    }

    #[test]
    fn proto_frame_wire_tags_and_required_fields_match_schema() {
        let frame = proto::Frame {
            seq_id: 1,
            log_id: 2,
            service: 3,
            method: 1,
            headers: vec![proto::Header {
                key: "k".to_string(),
                value: "v".to_string(),
            }],
            payload_encoding: Some("utf8".to_string()),
            payload_type: Some("json".to_string()),
            payload: Some(b"{}".to_vec()),
            log_id_new: Some("log-9".to_string()),
        };

        let encoded = frame.encode_to_vec();
        // Verify exact proto2 field tags 1..=9 against proto/ws.proto.
        let expected: Vec<u8> = vec![
            0x08, 0x01, // tag 1 (varint): SeqID = 1
            0x10, 0x02, // tag 2 (varint): LogID = 2
            0x18, 0x03, // tag 3 (varint): service = 3
            0x20, 0x01, // tag 4 (varint): method = 1
            0x2a, 0x06, 0x0a, 0x01, b'k', 0x12, 0x01, b'v', // tag 5 (len): Header
            0x32, 0x04, b'u', b't', b'f', b'8', // tag 6 (len): payload_encoding
            0x3a, 0x04, b'j', b's', b'o', b'n', // tag 7 (len): payload_type
            0x42, 0x02, b'{', b'}', // tag 8 (len): payload
            0x4a, 0x05, b'l', b'o', b'g', b'-', b'9', // tag 9 (len): LogIDNew
        ];
        assert_eq!(encoded, expected);
        assert_eq!(proto::Frame::decode(encoded.as_slice()).unwrap(), frame);

        // Proto2 required fields are always encoded on the wire even when zero/empty,
        // while None optional fields are omitted.
        let zero_frame = proto::Frame {
            seq_id: 0,
            log_id: 0,
            service: 0,
            method: 0,
            headers: Vec::new(),
            payload_encoding: None,
            payload_type: None,
            payload: None,
            log_id_new: None,
        };
        assert_eq!(
            zero_frame.encode_to_vec(),
            vec![0x08, 0x00, 0x10, 0x00, 0x18, 0x00, 0x20, 0x00]
        );
    }
}
