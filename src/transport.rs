use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use http::header::{CONTENT_TYPE, HeaderValue, USER_AGENT as UA_HEADER};
use serde_json::Value;
use tokio::time::{Instant, timeout};
use tracing::Instrument;

use crate::config::Config;
use crate::constants::{
    AccessTokenType, AppType, CUSTOM_REQUEST_ID, ERR_CODE_ACCESS_TOKEN_INVALID,
    ERR_CODE_APP_ACCESS_TOKEN_INVALID, ERR_CODE_APP_TICKET_INVALID,
    ERR_CODE_TENANT_ACCESS_TOKEN_INVALID, USER_AGENT,
};
use crate::error::LarkError;
use crate::req::{ApiReq, FormDataValue, ReqBody, RequestOption};
use crate::resp::{ApiResp, CodeError, RawResponse, diagnostic_header_id};
use crate::token::{AppTicketManager, TokenManager, usable_token};

mod diagnostics;
mod messaging;
pub(crate) use diagnostics::SensitiveResource;
pub(crate) use messaging::validate_message_key;

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ReplayPolicy {
    #[default]
    Standard,
    /// Retry at the SDK boundary only. A redirect can drop a query key.
    SameRequest,
    Never,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct RequestPolicy {
    pub(crate) replay: ReplayPolicy,
    pub(crate) sensitive: Option<SensitiveResource>,
}

impl RequestPolicy {
    pub(crate) fn for_request(config: &Config, req: &ApiReq) -> Self {
        let sensitive = SensitiveResource::for_request(config, req);
        // Apply single-attempt policies to raw and compatibility calls as well.
        let replay = match (&req.http_method, sensitive) {
            (_, Some(SensitiveResource::Messaging(route))) => route.replay(req),
            (
                &http::Method::POST | &http::Method::PATCH | &http::Method::DELETE,
                Some(SensitiveResource::Agent(_)),
            )
            | (
                &http::Method::GET,
                Some(SensitiveResource::AGENT_EVENTS | SensitiveResource::COWORKER_STREAM),
            )
            | (&http::Method::POST, Some(SensitiveResource::Coworker(_)))
            | (
                &http::Method::PUT,
                Some(
                    SensitiveResource::SparkAvailableScope | SensitiveResource::SparkReleaseUpdate,
                ),
            )
            | (&http::Method::POST | &http::Method::DELETE, Some(SensitiveResource::BotMenu))
            | (&http::Method::POST, Some(SensitiveResource::AttendanceReportDelete))
            | (&http::Method::POST, Some(SensitiveResource::MINUTES_CLIP))
            | (&http::Method::POST, Some(SensitiveResource::CorehrWrite(_)))
            | (&http::Method::POST, Some(SensitiveResource::MailWrite(_)))
            | (
                &http::Method::PUT,
                Some(SensitiveResource::MailWrite(
                    diagnostics::MAIL_MESSAGE_MODIFY | diagnostics::MAIL_AUTO_REPLY,
                )),
            ) => ReplayPolicy::Never,
            (&http::Method::GET, Some(SensitiveResource::PrivateOperation(_))) => {
                ReplayPolicy::SameRequest
            }
            (_, Some(SensitiveResource::PrivateOperation(_))) => ReplayPolicy::Never,
            _ => ReplayPolicy::Standard,
        };
        Self { replay, sensitive }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SendMode<'a> {
    Resource(RequestPolicy),
    Delivery(RequestPolicy, &'a str),
    ResolvedAbsolute,
    OAuthGrantOnce,
}

impl SendMode<'_> {
    fn restrict_http_replay(self) -> bool {
        self == Self::OAuthGrantOnce
            || matches!(self, Self::Resource(policy) | Self::Delivery(policy, _) if policy.replay != ReplayPolicy::Standard)
    }

    fn without_replay(self) -> bool {
        matches!(self, Self::Resource(policy) | Self::Delivery(policy, _) if policy.replay == ReplayPolicy::Never)
    }

    fn sensitive(self) -> Option<SensitiveResource> {
        match self {
            Self::Resource(policy) | Self::Delivery(policy, _) => policy.sensitive,
            Self::ResolvedAbsolute | Self::OAuthGrantOnce => None,
        }
    }
}

pub(crate) fn request<'a>(
    config: &'a Config,
    api_req: &'a ApiReq,
    option: &'a RequestOption,
    policy: RequestPolicy,
) -> BoxFuture<'a, Result<ApiResp, LarkError>> {
    Box::pin(async move {
        let span = request_span(api_req, policy);

        let source = span.in_scope(|| prepare_request(config, api_req, option, policy))?;

        do_request(config, api_req, option, source, policy)
            .instrument(span)
            .await
    })
}

#[derive(Clone, Copy)]
pub(crate) enum StreamMode {
    Download {
        error_limit: Option<usize>,
    },
    /// The event decoder handles JSON rejections, including HTTP 200 responses.
    Events,
}

pub(crate) fn request_stream<'a>(
    config: &'a Config,
    api_req: &'a ApiReq,
    option: &'a RequestOption,
    policy: RequestPolicy,
    stream_mode: StreamMode,
) -> BoxFuture<'a, Result<StreamResp, LarkError>> {
    Box::pin(async move {
        let span = request_span(api_req, policy);

        let source = span.in_scope(|| prepare_request(config, api_req, option, policy))?;

        do_request_stream(config, api_req, option, source, policy, stream_mode)
            .instrument(span)
            .await
    })
}

pub(crate) async fn request_typed<T: for<'de> serde::Deserialize<'de>>(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    policy: RequestPolicy,
) -> Result<(ApiResp, RawResponse<T>), LarkError> {
    let resp = request(config, api_req, option, policy).await?;

    // Single-attempt writes have always decoded the platform envelope.
    if option.file_download && policy.replay == ReplayPolicy::Standard {
        return Ok((
            resp,
            RawResponse {
                code_error: CodeError::default(),
                data: None,
            },
        ));
    }

    let raw = resp.decode_json().map_err(|error| match policy.sensitive {
        Some(resource) => resource.redact_error(&resp, error),
        None => error,
    })?;
    Ok((resp, raw))
}

#[derive(Debug)]
pub(crate) struct StreamResp {
    pub(crate) api_resp: ApiResp,
    pub(crate) body: StreamBody,
}

#[derive(Debug)]
pub(crate) struct StreamBody {
    replay: std::collections::VecDeque<bytes::Bytes>,
    inner: Option<aioduct::BodyStreamSend>,
}

impl StreamBody {
    fn streaming(inner: aioduct::BodyStreamSend) -> Self {
        Self {
            replay: std::collections::VecDeque::new(),
            inner: Some(inner),
        }
    }

    fn replay(chunk: bytes::Bytes) -> Self {
        Self {
            replay: [chunk].into(),
            inner: None,
        }
    }

    pub(crate) async fn next_chunk(&mut self) -> Result<Option<bytes::Bytes>, LarkError> {
        if let Some(chunk) = self.replay.pop_front() {
            return Ok(Some(chunk));
        }

        let Some(inner) = &mut self.inner else {
            return Ok(None);
        };

        match inner.next().await {
            Some(Ok(chunk)) => Ok(Some(chunk)),
            Some(Err(err)) => Err(LarkError::Http(err)),
            None => {
                self.inner = None;
                Ok(None)
            }
        }
    }
}

fn diagnostic_path(api_req: &ApiReq, resource: Option<SensitiveResource>) -> &str {
    if let Some(path) = resource.and_then(SensitiveResource::path_template) {
        return path;
    }
    api_req
        .api_path
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
}

fn request_span(api_req: &ApiReq, policy: RequestPolicy) -> tracing::Span {
    tracing::info_span!(
        "lark.request",
        method = %api_req.http_method,
        path = %diagnostic_path(api_req, policy.sensitive),
    )
}

#[derive(Clone, Copy)]
enum CredentialSource<'a> {
    Anonymous,
    Explicit(&'a str),
    Tenant,
    App,
}

pub(crate) fn explicit_user_or_tenant_token(option: &RequestOption) -> Option<&str> {
    option
        .user_access_token
        .as_deref()
        .or(option.tenant_access_token.as_deref())
}

pub(crate) fn uses_managed_tokens(config: &Config) -> bool {
    config.enable_token_cache || config.client_assertion_provider.is_some()
}

fn prepare_request<'a>(
    config: &Config,
    api_req: &ApiReq,
    option: &'a RequestOption,
    policy: RequestPolicy,
) -> Result<CredentialSource<'a>, LarkError> {
    validate(config, api_req, option)?;
    if let Some(SensitiveResource::Messaging(route)) = policy.sensitive {
        route.validate(config, api_req, option)?;
    }
    let supported = &api_req.supported_access_token_types;
    if supported.is_empty() || supported.contains(&AccessTokenType::None) {
        return Ok(CredentialSource::Anonymous);
    }

    if let Some(token) = explicit_user_or_tenant_token(option) {
        return Ok(CredentialSource::Explicit(token));
    }
    if let Some(token) = option.app_access_token.as_deref() {
        if config.client_assertion_provider.is_some() {
            return Err(LarkError::ClientAssertion(
                "AppAccessToken APIs are not available in ClientAssertion mode".into(),
            ));
        }
        return Ok(CredentialSource::Explicit(token));
    }
    if !uses_managed_tokens(config) {
        return Ok(CredentialSource::Anonymous);
    }
    if supported.contains(&AccessTokenType::Tenant) {
        return Ok(CredentialSource::Tenant);
    }
    if supported.contains(&AccessTokenType::App) {
        return Ok(CredentialSource::App);
    }
    Ok(CredentialSource::Anonymous)
}

fn validate(config: &Config, api_req: &ApiReq, option: &RequestOption) -> Result<(), LarkError> {
    if config.app_id.is_empty() {
        return Err(LarkError::IllegalParam("app_id is empty".to_string()));
    }

    let has_manual_token = option.user_access_token.is_some()
        || option.tenant_access_token.is_some()
        || option.app_access_token.is_some();

    if config.client_assertion_provider.is_none()
        && config.app_secret.is_empty()
        && !has_manual_token
    {
        return Err(LarkError::IllegalParam("app_secret is empty".to_string()));
    }

    let requires_token = !api_req.supported_access_token_types.is_empty()
        && !api_req
            .supported_access_token_types
            .contains(&AccessTokenType::None);
    if config.app_type == AppType::Marketplace
        && config.client_assertion_provider.is_some()
        && !config.enable_token_cache
        && requires_token
        && !has_manual_token
    {
        return Err(LarkError::IllegalParam("access token is empty".to_string()));
    }

    if config.app_type == AppType::Marketplace {
        let needs_tenant_token = api_req
            .supported_access_token_types
            .contains(&AccessTokenType::Tenant);
        if needs_tenant_token
            && uses_managed_tokens(config)
            && option
                .tenant_key
                .as_deref()
                .is_none_or(|key| key.trim().is_empty())
        {
            return Err(LarkError::IllegalParam("tenant key is empty".to_string()));
        }
    }

    if let Some(ref headers) = option.headers {
        if headers.contains_key("X-Request-Id") {
            return Err(LarkError::IllegalParam(
                "use X-Request-Id as header key is not allowed".to_string(),
            ));
        }
        if headers.contains_key("Request-Id") {
            return Err(LarkError::IllegalParam(
                "use Request-Id as header key is not allowed".to_string(),
            ));
        }
    }

    validate_token_type(&api_req.supported_access_token_types, option)?;

    if let Some(binding) = &option.dpop_binding {
        if option.headers.as_ref().is_some_and(|headers| {
            headers.contains_key(http::header::AUTHORIZATION) || headers.contains_key("DPoP")
        }) {
            return Err(LarkError::DPoPBinding(
                "Authorization and DPoP headers cannot be overridden for a DPoP request".into(),
            ));
        }
        if option.user_access_token.as_deref() != Some(binding.access_token()) {
            return Err(LarkError::DPoPBinding(
                "user_access_token does not match the DPoP binding".to_string(),
            ));
        }
        if !api_req
            .supported_access_token_types
            .contains(&AccessTokenType::User)
            || api_req
                .supported_access_token_types
                .contains(&AccessTokenType::None)
        {
            return Err(LarkError::DPoPBinding(
                "the request does not select a user access token".to_string(),
            ));
        }
    }

    Ok(())
}

fn validate_token_type(
    supported: &[AccessTokenType],
    option: &RequestOption,
) -> Result<(), LarkError> {
    if supported.is_empty() || supported.contains(&AccessTokenType::None) {
        return Ok(());
    }

    if option.user_access_token.is_some() && !supported.contains(&AccessTokenType::User) {
        return Err(LarkError::IllegalParam(
            "user access token is not supported for this API".to_string(),
        ));
    }
    if option.tenant_access_token.is_some() && !supported.contains(&AccessTokenType::Tenant) {
        return Err(LarkError::IllegalParam(
            "tenant access token is not supported for this API".to_string(),
        ));
    }
    if option.app_access_token.is_some() && !supported.contains(&AccessTokenType::App) {
        return Err(LarkError::IllegalParam(
            "app access token is not supported for this API".to_string(),
        ));
    }

    Ok(())
}

async fn do_request(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    source: CredentialSource<'_>,
    policy: RequestPolicy,
) -> Result<ApiResp, LarkError> {
    // Resolve a delivery once so even a stateful gateway cannot change the
    // target between SDK attempts. Authentication proofs are still fresh.
    let destination = match policy.sensitive {
        Some(SensitiveResource::Messaging(route)) => route.resolve_delivery(config, api_req)?,
        _ => None,
    };
    let mode = match destination.as_deref() {
        Some(url) => SendMode::Delivery(policy, url),
        None => SendMode::Resource(policy),
    };
    send_request(config, option, source, policy, |credentials| async move {
        let mut attempt = option.clone();
        if attempt.dpop_binding.is_none() {
            attempt.dpop_binding = credentials.binding;
        }
        let resp = raw_send_inner(
            config,
            api_req,
            &attempt,
            credentials.token.as_deref(),
            mode,
        )
        .await?;
        let Some(error) = token_rejection(config, &resp, mode).await else {
            return Ok(RequestAttempt::Done(resp));
        };
        Ok(RequestAttempt::TokenRejected(
            error.into(),
            credentials.token,
        ))
    })
    .await
}

fn token_rejection<'a>(
    config: &'a Config,
    resp: &'a ApiResp,
    mode: SendMode<'a>,
) -> BoxFuture<'a, Option<CodeError>> {
    Box::pin(async move {
        // Single-attempt responses belong to the resource decoder, including token errors.
        if mode.without_replay() || !is_json_content_type(resp) || resp.raw_body.is_empty() {
            return None;
        }

        let raw_body = &resp.raw_body;
        let Ok(mut code_err) = serde_json::from_slice::<CodeError>(raw_body) else {
            return None;
        };

        if code_err.code == ERR_CODE_APP_TICKET_INVALID
            && !(config.app_type == AppType::Marketplace
                && config.client_assertion_provider.is_some())
        {
            let atm = AppTicketManager::new(config.token_cache.clone());
            let _ = atm.apply_app_ticket(config).await;
        }
        if is_token_invalid_error(code_err.code) {
            // A token rejection can bypass the resource decoder.
            if let Some(resource) = mode.sensitive() {
                let body_id = code_err
                    .error
                    .as_ref()
                    .and_then(|info| info.log_id.as_deref());
                return Some(resource.rejection(resp, code_err.code, body_id));
            }
            if let Some(id) = resp.diagnostic_id() {
                let info = code_err.error.get_or_insert_with(Default::default);
                if info
                    .log_id
                    .as_deref()
                    .is_none_or(|value| value.trim().is_empty())
                {
                    info.log_id = Some(id.to_owned());
                }
            }
            return Some(code_err);
        }

        None
    })
}

async fn do_request_stream(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    source: CredentialSource<'_>,
    policy: RequestPolicy,
    stream_mode: StreamMode,
) -> Result<StreamResp, LarkError> {
    let mode = SendMode::Resource(policy);
    send_request(config, option, source, policy, |credentials| async move {
        let mut attempt = option.clone();
        if attempt.dpop_binding.is_none() {
            attempt.dpop_binding = credentials.binding;
        }
        let resp = raw_send_stream_inner(
            config,
            api_req,
            &attempt,
            credentials.token.as_deref(),
            mode,
            stream_mode,
        )
        .await?;
        Ok(match token_rejection(config, &resp.api_resp, mode).await {
            Some(error) => RequestAttempt::TokenRejected(error.into(), credentials.token),
            None => RequestAttempt::Done(resp),
        })
    })
    .await
}

enum RequestAttempt<T> {
    Done(T),
    TokenRejected(LarkError, Option<String>),
}

async fn send_request<T, F, Fut>(
    config: &Config,
    option: &RequestOption,
    source: CredentialSource<'_>,
    policy: RequestPolicy,
    mut send: F,
) -> Result<T, LarkError>
where
    F: FnMut(ResolvedCredentials) -> Fut,
    Fut: Future<Output = Result<RequestAttempt<T>, LarkError>>,
{
    let attempts = match policy.replay {
        ReplayPolicy::Standard | ReplayPolicy::SameRequest => config.max_attempts,
        ReplayPolicy::Never => 1,
    };
    let mut refreshed: Option<ResolvedCredentials> = None;
    for attempt in 1..=attempts {
        let credentials = match &refreshed {
            // A failed cache write must not bring back a rejected token.
            Some(replacement) => replacement.clone(),
            None => resolve_credentials(config, option, source, None).await?,
        };
        match send(credentials).await {
            Ok(RequestAttempt::Done(value)) => return Ok(value),
            Ok(RequestAttempt::TokenRejected(error, rejected)) => {
                if refreshed.is_some()
                    || attempt == attempts
                    || !matches!(source, CredentialSource::App | CredentialSource::Tenant)
                {
                    return Err(error);
                }
                let replacement =
                    resolve_credentials(config, option, source, rejected.as_deref()).await?;
                if !replacement
                    .token
                    .as_deref()
                    .is_some_and(|token| usable_token(token, rejected.as_deref()))
                {
                    return Err(error);
                }
                refreshed = Some(replacement);
            }
            Err(LarkError::DialFailed(_) | LarkError::ServerTimeout(_)) if attempt < attempts => {
                continue;
            }
            Err(error) => return Err(error),
        }
    }
    Err(LarkError::MaxRetries)
}

#[derive(Clone)]
struct ResolvedCredentials {
    token: Option<String>,
    binding: Option<crate::dpop::DPoPBinding>,
}

async fn resolve_credentials(
    config: &Config,
    option: &RequestOption,
    source: CredentialSource<'_>,
    rejected: Option<&str>,
) -> Result<ResolvedCredentials, LarkError> {
    let manager = || TokenManager::new(config.token_cache.clone());
    let token = match source {
        CredentialSource::Anonymous => None,
        CredentialSource::Explicit(token) => Some(token.to_owned()),
        CredentialSource::App => Some(
            manager()
                .resolve_app_access_token(config, option.app_ticket.as_deref(), rejected)
                .await?,
        ),
        CredentialSource::Tenant => {
            let issued = manager()
                .resolve_tenant_access_token(
                    config,
                    option.tenant_key.as_deref(),
                    option.app_ticket.as_deref(),
                    rejected,
                )
                .await?;
            return Ok(ResolvedCredentials {
                token: Some(issued.access_token),
                binding: issued.dpop_binding,
            });
        }
    };
    Ok(ResolvedCredentials {
        token,
        binding: None,
    })
}

pub(crate) async fn raw_send_absolute_url(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    bearer_token: Option<&str>,
) -> Result<ApiResp, LarkError> {
    if config.platform_url_resolver.is_none() {
        return raw_send_resolved_absolute_url(config, api_req, option, bearer_token).await;
    }
    let mut resolved = api_req.clone();
    resolved.api_path =
        crate::url_resolver::resolve(config.platform_url_resolver.as_ref(), &api_req.api_path)?;
    raw_send_resolved_absolute_url(config, &resolved, option, bearer_token).await
}

// Device and refresh grants can consume a credential. Keep the caller's
// request options, but never replay a POST or log bodies after URL rewriting.
pub(crate) async fn send_oauth_grant_once(
    config: &Config,
    mut req: ApiReq,
    option: &RequestOption,
) -> Result<ApiResp, LarkError> {
    req.api_path =
        crate::url_resolver::resolve(config.platform_url_resolver.as_ref(), &req.api_path)?;
    raw_send_inner(config, &req, option, None, SendMode::OAuthGrantOnce).await
}

// URL has already been resolved before constructing an OAuth DPoP proof.
pub(crate) async fn raw_send_resolved_absolute_url(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    bearer_token: Option<&str>,
) -> Result<ApiResp, LarkError> {
    raw_send_inner(
        config,
        api_req,
        option,
        bearer_token,
        SendMode::ResolvedAbsolute,
    )
    .await
}

pub(crate) async fn raw_send(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    bearer_token: Option<&str>,
) -> Result<ApiResp, LarkError> {
    raw_send_inner(
        config,
        api_req,
        option,
        bearer_token,
        SendMode::Resource(RequestPolicy::default()),
    )
    .await
}

struct HttpDiagnostics {
    url: String,
    omit_bodies: bool,
}

impl HttpDiagnostics {
    fn new(raw_url: &str, method: &http::Method, mode: SendMode<'_>) -> Self {
        let Some(mut url) = crate::url_resolver::sanitized_url(raw_url) else {
            return Self {
                url: "<invalid destination>".into(),
                omit_bodies: true,
            };
        };
        // A resolver can replace the entire path. Prefer the logical request's policy.
        let resource = mode
            .sensitive()
            .or_else(|| SensitiveResource::from_path(url.path(), method));
        if let Some(template) = resource.and_then(SensitiveResource::path_template) {
            url.set_path(template);
        }
        Self {
            omit_bodies: mode == SendMode::OAuthGrantOnce
                || resource.is_some()
                || is_sensitive_token_path(url.path()),
            url: url.into(),
        }
    }
}

struct ReceivedResponse {
    diagnostics: HttpDiagnostics,
    response: aioduct::Response,
    body_timeout: Duration,
}

fn receive_response<'a>(
    config: &'a Config,
    api_req: &'a ApiReq,
    option: &'a RequestOption,
    bearer_token: Option<&'a str>,
    mode: SendMode<'a>,
) -> BoxFuture<'a, Result<ReceivedResponse, LarkError>> {
    Box::pin(async move {
        let received = send_http_response(config, api_req, option, bearer_token, mode).await?;
        let status = received.response.status();
        // Some resources decode the redirect itself to preserve diagnostic IDs.
        if mode.restrict_http_replay()
            && status.is_redirection()
            && !mode
                .sensitive()
                .is_some_and(SensitiveResource::decode_redirect)
        {
            return Err(LarkError::Http(aioduct::Error::Status(status)));
        }
        if let Err(error) = check_status_errors(
            diagnostic_path(api_req, mode.sensitive()),
            status.as_u16(),
            received.response.headers(),
        ) {
            if mode
                .sensitive()
                .is_some_and(|resource| resource.gateway_diagnostics(&api_req.http_method))
            {
                return Err(sensitive_gateway_diagnostics(
                    error,
                    received.response,
                    received.body_timeout,
                )
                .await);
            }
            return Err(error);
        }

        Ok(received)
    })
}

fn response_body_timeout(status: u16, headers: &http::HeaderMap) -> LarkError {
    let mut message = format!("timed out reading response body (HTTP {status})");
    if let Some(id) = diagnostic_header_id(headers) {
        message.push_str(&format!(" (diagnostic ID: {id})"));
    }
    LarkError::ClientTimeout(message)
}

async fn raw_send_inner(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    bearer_token: Option<&str>,
    mode: SendMode<'_>,
) -> Result<ApiResp, LarkError> {
    let ReceivedResponse {
        diagnostics,
        response,
        body_timeout,
    } = receive_response(config, api_req, option, bearer_token, mode).await?;
    let status_code = response.status().as_u16();
    let mut api_resp = ApiResp {
        status_code,
        header: response.headers().clone(),
        raw_body: Vec::new(),
    };
    api_resp.raw_body = timeout(body_timeout, response.bytes())
        .await
        .map_err(|_| response_body_timeout(status_code, &api_resp.header))?
        .map_err(|error| match mode.sensitive() {
            Some(resource) => resource.body_error(&api_resp),
            None => LarkError::Http(error),
        })?
        .to_vec();

    log_buffered_response(
        config,
        &diagnostics,
        status_code,
        &api_resp.header,
        &api_resp.raw_body,
    );
    Ok(api_resp)
}

async fn raw_send_stream_inner(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    bearer_token: Option<&str>,
    mode: SendMode<'_>,
    stream_mode: StreamMode,
) -> Result<StreamResp, LarkError> {
    let ReceivedResponse {
        diagnostics,
        response,
        body_timeout,
    } = receive_response(config, api_req, option, bearer_token, mode).await?;
    let status_code = response.status().as_u16();
    let header = response.headers().clone();

    if let StreamMode::Download { error_limit } = stream_mode
        && !(200..300).contains(&status_code)
        && is_json_header(&header)
    {
        let read_error = async {
            let Some(limit) = error_limit else {
                return response
                    .bytes()
                    .await
                    .map(|bytes| bytes.to_vec())
                    .map_err(LarkError::Http);
            };
            let mut body = StreamBody::streaming(response.into_bytes_stream());
            let mut bytes = Vec::new();
            while bytes.len() < limit {
                let Some(chunk) = body.next_chunk().await? else {
                    break;
                };
                bytes.extend_from_slice(&chunk[..chunk.len().min(limit - bytes.len())]);
            }
            Ok(bytes)
        };
        let raw_body = timeout(body_timeout, read_error)
            .await
            .map_err(|_| response_body_timeout(status_code, &header))??;
        log_buffered_response(config, &diagnostics, status_code, &header, &raw_body);

        return Ok(StreamResp {
            api_resp: ApiResp {
                status_code,
                header,
                raw_body: raw_body.clone(),
            },
            body: StreamBody::replay(bytes::Bytes::from(raw_body)),
        });
    }

    log_stream_response(config, &diagnostics.url, status_code);

    Ok(StreamResp {
        api_resp: ApiResp {
            status_code,
            header,
            raw_body: Vec::new(),
        },
        body: StreamBody::streaming(response.into_bytes_stream()),
    })
}

async fn send_http_response(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    bearer_token: Option<&str>,
    mode: SendMode<'_>,
) -> Result<ReceivedResponse, LarkError> {
    let resolved;
    let full_url = match mode {
        SendMode::Delivery(_, url) => url,
        SendMode::ResolvedAbsolute | SendMode::OAuthGrantOnce => api_req.api_path.as_str(),
        SendMode::Resource(_) => {
            let logical = build_url(config, api_req);
            resolved =
                crate::url_resolver::resolve(config.platform_url_resolver.as_ref(), &logical)?;
            &resolved
        }
    };
    let diagnostics = HttpDiagnostics::new(full_url, &api_req.http_method, mode);
    let has_dpop = config.default_headers.contains_key("dpop")
        || option.dpop_binding.is_some()
        || option
            .headers
            .as_ref()
            .is_some_and(|headers| headers.contains_key("dpop"));
    let client = if mode.restrict_http_replay() {
        &config.non_replaying_http_client
    } else if has_dpop && config.platform_url_resolver.is_some() {
        &config.dpop_http_client
    } else {
        &config.http_client
    };
    let mut builder = client
        .request(api_req.http_method.clone(), full_url)
        .map_err(|e| LarkError::IllegalParam(format!("invalid url: {e}")))?;

    builder = builder.header(UA_HEADER, HeaderValue::from_static(USER_AGENT));

    if let Some(ref id) = option.request_id {
        builder = builder
            .header_str(CUSTOM_REQUEST_ID, id.as_str())
            .map_err(|e| LarkError::IllegalParam(format!("invalid request id header: {e}")))?;
    } else {
        let id = uuid::Uuid::new_v4().to_string();
        builder = builder
            .header_str(CUSTOM_REQUEST_ID, &id)
            .map_err(|e| LarkError::IllegalParam(format!("invalid request id header: {e}")))?;
    }

    if let Some(token) = bearer_token.filter(|_| option.dpop_binding.is_none()) {
        builder = builder.bearer_auth(token);
    }

    if option.need_helpdesk_auth
        && let Some(ref auth_token) = config.helpdesk_auth_token
    {
        builder = builder
            .header_str("X-Lark-Helpdesk-Authorization", auth_token.as_str())
            .map_err(|e| LarkError::IllegalParam(format!("invalid helpdesk header: {e}")))?;
    }

    for (key, value) in &config.default_headers {
        builder = builder.header(key.clone(), value.clone());
    }
    if let Some(ref headers) = option.headers {
        for (key, value) in headers {
            builder = builder.header(key.clone(), value.clone());
        }
    }

    if let Some(binding) = &option.dpop_binding {
        if bearer_token != Some(binding.access_token()) {
            return Err(LarkError::DPoPBinding(
                "selected token does not match the DPoP binding".to_string(),
            ));
        }
        let now = config.dpop_clock.now_unix_seconds()?;
        let proof = binding.proof(api_req.http_method.as_str(), full_url, now)?;
        builder = builder
            .header_str("Authorization", &format!("DPoP {}", binding.access_token()))
            .map_err(|e| LarkError::DPoPBinding(format!("invalid DPoP authorization: {e}")))?
            .header_str("DPoP", &proof)
            .map_err(|e| LarkError::DPoPBinding(format!("invalid DPoP proof header: {e}")))?;
    }

    match &api_req.body {
        Some(ReqBody::Json(value)) => {
            builder = builder.json(value).map_err(|e| {
                LarkError::IllegalParam(format!("failed to serialize json body: {e}"))
            })?;
        }
        Some(ReqBody::UrlEncoded(fields)) => {
            let body = url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs(
                    fields
                        .iter()
                        .map(|(key, value)| (key.as_str(), value.as_str())),
                )
                .finish();
            builder = builder
                .header(
                    http::header::CONTENT_TYPE,
                    http::HeaderValue::from_static("application/x-www-form-urlencoded"),
                )
                .body(body.into_bytes());
        }
        Some(ReqBody::FormData(fields)) => {
            let mut form = aioduct::Multipart::new();
            for field in fields {
                match &field.value {
                    FormDataValue::Text(text) => {
                        form = form.text(field.name.clone(), text.clone());
                    }
                    FormDataValue::File {
                        filename,
                        data,
                        content_type,
                    } => {
                        let ct = content_type
                            .as_deref()
                            .unwrap_or("application/octet-stream");
                        form = form.file(field.name.clone(), filename.clone(), ct, data.clone());
                    }
                }
            }
            builder = builder.multipart(form);
        }
        None => {}
    }

    if config.log_req_at_debug {
        let diagnostic_url = &diagnostics.url;
        let sensitive_endpoint = config.platform_url_resolver.is_some() || diagnostics.omit_bodies;
        match &api_req.body {
            Some(ReqBody::Json(_)) if sensitive_endpoint => {
                tracing::debug!(
                    method = %api_req.http_method,
                    url = %diagnostic_url,
                    body = "<omitted sensitive token request>",
                    "lark.request"
                );
            }
            Some(ReqBody::Json(v)) => {
                let redacted = redact_json_for_logging(v.as_value());
                tracing::debug!(
                    method = %api_req.http_method,
                    url = %diagnostic_url,
                    body = %redacted,
                    "lark.request"
                );
            }
            Some(ReqBody::UrlEncoded(_)) if sensitive_endpoint => {
                tracing::debug!(
                    method = %api_req.http_method,
                    url = %diagnostic_url,
                    body = "<omitted sensitive token request>",
                    "lark.request"
                );
            }
            Some(ReqBody::UrlEncoded(_)) => {
                tracing::debug!(
                    method = %api_req.http_method,
                    url = %diagnostic_url,
                    body = "<urlencoded>",
                    "lark.request"
                );
            }
            Some(ReqBody::FormData(_)) => {
                tracing::debug!(
                    method = %api_req.http_method,
                    url = %diagnostic_url,
                    body = "<multipart>",
                    "lark.request"
                );
            }
            None => {
                tracing::debug!(
                    method = %api_req.http_method,
                    url = %diagnostic_url,
                    "lark.request"
                );
            }
        }
    }

    // aioduct's timeout ends at the headers. Only SDK-owned body reads
    // consume the rest of this attempt's budget.
    let started = Instant::now();
    let response = builder.send().await.map_err(|e| {
        let url = HttpDiagnostics::new(&e.url().to_string(), &api_req.http_method, mode).url;
        let err = e.into_error();
        match err {
            aioduct::Error::Timeout => {
                tracing::debug!(%url, "request timed out");
                LarkError::ClientTimeout(format!("request timed out at {url}"))
            }
            aioduct::Error::Io(ref io_err)
                if matches!(
                    io_err.kind(),
                    std::io::ErrorKind::ConnectionRefused
                        | std::io::ErrorKind::ConnectionReset
                        | std::io::ErrorKind::ConnectionAborted
                ) =>
            {
                LarkError::DialFailed(format!("{err} at {url}"))
            }
            other => LarkError::Http(other),
        }
    })?;

    Ok(ReceivedResponse {
        diagnostics,
        response,
        body_timeout: config.req_timeout.saturating_sub(started.elapsed()),
    })
}

fn check_status_errors(
    path: &str,
    status_code: u16,
    headers: &http::HeaderMap,
) -> Result<(), LarkError> {
    if status_code == 504 {
        let log_id = headers
            .get("X-Tt-Logid")
            .or_else(|| headers.get("X-Request-Id"))
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        tracing::info!(
            %path,
            log_id = %log_id,
            "server timeout (504)"
        );
        return Err(LarkError::ServerTimeout(
            "server returned 504 Gateway Timeout".to_string(),
        ));
    }

    if status_code == 429 {
        let log_id = headers
            .get("X-Tt-Logid")
            .or_else(|| headers.get("X-Request-Id"))
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        tracing::info!(
            %path,
            log_id = %log_id,
            "rate limited (429)"
        );
        return Err(LarkError::RateLimited(
            "server returned 429 Too Many Requests".to_string(),
        ));
    }

    Ok(())
}

async fn sensitive_gateway_diagnostics(
    error: LarkError,
    response: aioduct::Response,
    timeout: std::time::Duration,
) -> LarkError {
    let (mut message, kind): (String, fn(String) -> LarkError) = match error {
        LarkError::RateLimited(message) => (message, LarkError::RateLimited),
        LarkError::ServerTimeout(message) => (message, LarkError::ServerTimeout),
        error => return error,
    };
    let headers = response.headers();
    let diagnostic_header = |name: &str| {
        headers
            .get(name)?
            .to_str()
            .ok()
            .filter(|id| !id.trim().is_empty())
    };
    let request_id = diagnostic_header(crate::constants::HTTP_HEADER_KEY_REQUEST_ID)
        .or_else(|| diagnostic_header(crate::constants::HTTP_HEADER_REQUEST_ID));
    let log_id = diagnostic_header(crate::constants::HTTP_HEADER_KEY_LOG_ID);
    for (label, id) in [("request ID", request_id), ("log ID", log_id)] {
        if let Some(id) = id {
            message.push_str(&format!(" ({label}: {id})"));
        }
    }

    // A gateway may interrupt or omit the body. Keep the HTTP error and any
    // IDs in that case. Only a numeric platform code is read from the body.
    let read_code = async {
        const BODY_LIMIT: usize = 4 * 1024;
        let mut stream = response.into_bytes_stream();
        let mut bytes = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.ok()?;
            if chunk.len() > BODY_LIMIT - bytes.len() {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        let body: Value = serde_json::from_slice(&bytes).ok()?;
        body.get("code")
            .and_then(Value::as_i64)
            .filter(|&code| code != 0)
    };
    if let Ok(Some(code)) = tokio::time::timeout(timeout, read_code).await {
        message.push_str(&format!(" (platform code: {code})"));
    }
    kind(message)
}

fn log_buffered_response(
    config: &Config,
    diagnostics: &HttpDiagnostics,
    status_code: u16,
    header: &http::HeaderMap,
    raw_body: &[u8],
) {
    let enabled = config
        .log_level
        .is_none_or(|lvl| lvl <= tracing::Level::DEBUG);
    if enabled {
        if config.log_req_at_debug && config.platform_url_resolver.is_none() {
            let content_type = header
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            let body_str = response_body_for_debug(diagnostics.omit_bodies, content_type, raw_body);
            tracing::debug!(
                status = status_code,
                url = %diagnostics.url,
                body = %body_str,
                "lark.response"
            );
        } else {
            tracing::debug!(status = status_code, url = %diagnostics.url, "lark.response");
        }
    }
}

fn log_stream_response(config: &Config, diagnostic_url: &str, status_code: u16) {
    let enabled = config
        .log_level
        .is_none_or(|lvl| lvl <= tracing::Level::DEBUG);
    if enabled {
        if config.log_req_at_debug {
            tracing::debug!(
                status = status_code,
                url = %diagnostic_url,
                body = "<streaming body>",
                "lark.response"
            );
        } else {
            tracing::debug!(status = status_code, url = %diagnostic_url, "lark.response");
        }
    }
}

fn response_body_for_debug<'a>(
    sensitive: bool,
    content_type: &str,
    raw_body: &'a [u8],
) -> std::borrow::Cow<'a, str> {
    if sensitive {
        return "<omitted sensitive token response>".into();
    }

    let content_type = content_type.to_ascii_lowercase();
    if content_type.contains("json") {
        match serde_json::from_slice::<Value>(raw_body) {
            Ok(value) => redact_json_for_logging(&value).to_string().into(),
            Err(_) => format!("<unparseable json> len {}", raw_body.len()).into(),
        }
    } else if content_type.contains("text") {
        String::from_utf8_lossy(raw_body)
    } else {
        format!("<binary> len {}", raw_body.len()).into()
    }
}

fn is_sensitive_token_path(path: &str) -> bool {
    matches!(
        path,
        crate::constants::OAUTH_TOKEN_URL_PATH
            | crate::constants::USER_OAUTH_TOKEN_URL_PATH
            | crate::constants::DEVICE_AUTHORIZATION_URL_PATH
            | crate::constants::TOKEN_REVOCATION_URL_PATH
            | crate::constants::APP_ACCESS_TOKEN_INTERNAL_URL_PATH
            | crate::constants::APP_ACCESS_TOKEN_URL_PATH
            | crate::constants::TENANT_ACCESS_TOKEN_INTERNAL_URL_PATH
            | crate::constants::TENANT_ACCESS_TOKEN_URL_PATH
            | crate::constants::APPLY_APP_TICKET_PATH
    )
}

fn redact_json_for_logging(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| {
                    let value = if is_sensitive_json_key(key) {
                        Value::String("<redacted>".to_string())
                    } else {
                        redact_json_for_logging(value)
                    };
                    (key.clone(), value)
                })
                .collect(),
        ),
        Value::Array(values) => Value::Array(values.iter().map(redact_json_for_logging).collect()),
        _ => value.clone(),
    }
}

fn is_sensitive_json_key(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    matches!(
        normalized.as_str(),
        "appsecret"
            | "appticket"
            | "clientassertion"
            | "accesstoken"
            | "refreshtoken"
            | "appaccesstoken"
            | "tenantaccesstoken"
    )
}

fn build_url(config: &Config, api_req: &ApiReq) -> String {
    const PATH_SEGMENT_ENCODE_SET: &percent_encoding::AsciiSet = &percent_encoding::CONTROLS
        .add(b' ')
        .add(b'"')
        .add(b'#')
        .add(b'%')
        .add(b'/')
        .add(b':')
        .add(b'<')
        .add(b'>')
        .add(b'?')
        .add(b'[')
        .add(b'\\')
        .add(b']')
        .add(b'^')
        .add(b'`')
        .add(b'{')
        .add(b'|')
        .add(b'}');

    let mut path = api_req.api_path.clone();

    for (key, value) in &api_req.path_params.0 {
        let placeholder = format!(":{key}");
        let encoded =
            percent_encoding::utf8_percent_encode(value, PATH_SEGMENT_ENCODE_SET).to_string();
        path = path.replace(&placeholder, &encoded);
    }

    let query = api_req.query_params.encode();

    let mut url = format!("{}{}", config.base_url, path);
    if !query.is_empty() {
        url.push('?');
        url.push_str(&query);
    }

    url
}

fn is_json_content_type(resp: &ApiResp) -> bool {
    is_json_header(&resp.header)
}

fn is_json_header(header: &http::HeaderMap) -> bool {
    header
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json"))
}

fn is_token_invalid_error(code: i64) -> bool {
    matches!(
        code,
        ERR_CODE_ACCESS_TOKEN_INVALID
            | ERR_CODE_APP_ACCESS_TOKEN_INVALID
            | ERR_CODE_TENANT_ACCESS_TOKEN_INVALID
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::req::ApiReq;

    fn test_config() -> Config {
        Config::new("test_id", "test_secret")
    }

    #[test]
    fn service_policy_matches_only_the_selected_method_and_route() {
        let mut config = test_config();
        config.base_url = "https://example.com/gateway".to_owned();
        let route = "/open-apis/mail/v1/user_mailboxes/private%2Fid/templates/draft/%2e%2e/item";
        let policy = |method, path| RequestPolicy::for_request(&config, &ApiReq::new(method, path));
        let read = policy(http::Method::GET, route);
        assert_eq!(
            read.sensitive,
            Some(SensitiveResource::PrivateOperation(
                "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id",
            ))
        );
        assert!(read.replay == ReplayPolicy::SameRequest);
        let update = policy(http::Method::PUT, route);
        assert_eq!(update.sensitive, read.sensitive);
        let named_id = "/open-apis/mail/v1/user_mailboxes/open-apis/templates/item";
        assert!(policy(http::Method::PUT, named_id) == update);
        assert!(update.replay == ReplayPolicy::Never);
        assert!(policy(http::Method::PATCH, route) == RequestPolicy::default());
        assert!(
            policy(
                http::Method::GET,
                "/open-apis/mail/v1/user_mailboxes/me/templates/id/extra"
            ) == RequestPolicy::default()
        );
    }

    #[tokio::test]
    async fn build_url_simple() {
        let config = test_config();
        let api_req = ApiReq::new(http::Method::GET, "/open-apis/im/v1/messages");
        assert_eq!(
            build_url(&config, &api_req),
            "https://open.feishu.cn/open-apis/im/v1/messages"
        );
    }

    #[tokio::test]
    async fn build_url_with_query_params() {
        let config = test_config();
        let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/im/v1/messages");
        api_req.query_params.set("page_size", "20");
        api_req.query_params.set("page_token", "abc");
        let url = build_url(&config, &api_req);
        assert!(url.starts_with("https://open.feishu.cn/open-apis/im/v1/messages?"));
        assert!(url.contains("page_size=20"));
        assert!(url.contains("page_token=abc"));
    }

    #[tokio::test]
    async fn build_url_with_path_params() {
        let config = test_config();
        let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/im/v1/messages/:message_id");
        api_req.path_params.set("message_id", "om_123");
        assert_eq!(
            build_url(&config, &api_req),
            "https://open.feishu.cn/open-apis/im/v1/messages/om_123"
        );
    }

    #[tokio::test]
    async fn build_url_custom_base() {
        let mut config = test_config();
        config.base_url = "https://open.larksuite.com".to_string();
        let api_req = ApiReq::new(http::Method::GET, "/open-apis/auth/v3/app_access_token");
        assert_eq!(
            build_url(&config, &api_req),
            "https://open.larksuite.com/open-apis/auth/v3/app_access_token"
        );
    }

    #[tokio::test]
    async fn build_url_path_params_percent_encoded() {
        let config = test_config();
        let mut api_req = ApiReq::new(http::Method::GET, "/open-apis/drive/v1/files/:file_token");
        api_req.path_params.set("file_token", "a/b?c#d e");
        let url = build_url(&config, &api_req);
        assert!(!url.contains("a/b?c#d e"));
        assert!(url.contains("a%2Fb%3Fc%23d%20e"));
    }

    #[tokio::test]
    async fn token_rejection_requires_buffered_json_token_error() {
        let config = test_config();
        let mut header = http::HeaderMap::new();
        header.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

        let token_error = ApiResp {
            status_code: 401,
            header: header.clone(),
            raw_body: format!(
                r#"{{"code":{ERR_CODE_TENANT_ACCESS_TOKEN_INVALID},"msg":"invalid token"}}"#
            )
            .into_bytes(),
        };
        assert!(matches!(
            token_rejection(
                &config,
                &token_error,
                SendMode::Resource(RequestPolicy::default())
            )
            .await,
            Some(CodeError {
                code: ERR_CODE_TENANT_ACCESS_TOKEN_INVALID,
                ..
            })
        ));

        let empty_body = ApiResp {
            status_code: 401,
            header,
            raw_body: Vec::new(),
        };
        assert!(
            token_rejection(
                &config,
                &empty_body,
                SendMode::Resource(RequestPolicy::default())
            )
            .await
            .is_none()
        );
    }

    #[test]
    fn drive_title_diagnostics_use_the_method_and_survive_gateway_rewrites() {
        let url = "https://example.org/open-apis/drive/v1/files/private-id?type=docx";
        let fallback = SendMode::Resource(RequestPolicy::default());
        let patch = HttpDiagnostics::new(url, &http::Method::PATCH, fallback);
        assert!(patch.omit_bodies);
        assert_eq!(
            patch.url,
            "https://example.org/open-apis/drive/v1/files/:file_token"
        );
        assert!(!HttpDiagnostics::new(url, &http::Method::DELETE, fallback).omit_bodies);

        let req = ApiReq::new(http::Method::PATCH, "/open-apis/drive/v1/files/private-id");
        let mode = SendMode::Resource(RequestPolicy::for_request(&test_config(), &req));
        let gateway = HttpDiagnostics::new(
            "https://example.org/gateway/private-id?token=private-token",
            &req.http_method,
            mode,
        );
        assert!(gateway.omit_bodies);
        assert_eq!(gateway.url, patch.url);
    }

    #[test]
    fn detects_sensitive_token_log_endpoints() {
        let is_sensitive_log_endpoint = |url: &str| {
            HttpDiagnostics::new(url, &http::Method::POST, SendMode::ResolvedAbsolute).omit_bodies
        };
        assert!(is_sensitive_log_endpoint(
            "https://open.feishu.cn/oauth/v3/token"
        ));
        assert!(is_sensitive_log_endpoint(
            "https://open.larksuite.com/open-apis/authen/v2/oauth/token"
        ));
        assert!(is_sensitive_log_endpoint(
            "https://open.feishu.cn/open-apis/auth/v3/app_access_token/internal?x=1"
        ));
        assert!(is_sensitive_log_endpoint(
            "https://open.feishu.cn/open-apis/auth/v3/tenant_access_token"
        ));
        assert!(is_sensitive_log_endpoint(
            "https://open.feishu.cn/open-apis/auth/v3/app_ticket/resend"
        ));
        assert!(is_sensitive_log_endpoint(
            "https://open.feishu.cn/open-apis/im/v1/messages"
        ));
        assert!(!is_sensitive_log_endpoint(
            "https://open.feishu.cn/open-apis/im/v1/messages/neighbor/extra"
        ));
    }

    #[test]
    fn redacts_sensitive_json_fields_recursively() {
        let value = serde_json::json!({
            "app_secret": "s3cr3t-value",
            "clientAssertion": "assertion-value",
            "nested": {
                "access_token": "access-value",
                "refreshToken": "refresh-value",
                "ordinary": "kept"
            },
            "items": [
                { "tenant_access_token": "tenant-value" },
                { "name": "visible" }
            ]
        });

        let redacted = redact_json_for_logging(&value);
        let rendered = redacted.to_string();
        assert!(!rendered.contains("s3cr3t-value"));
        assert!(!rendered.contains("assertion-value"));
        assert!(!rendered.contains("access-value"));
        assert!(!rendered.contains("refresh-value"));
        assert!(!rendered.contains("tenant-value"));
        assert!(rendered.contains("kept"));
        assert!(rendered.contains("visible"));
        assert_eq!(redacted["app_secret"], "<redacted>");
        assert_eq!(redacted["nested"]["ordinary"], "kept");
    }

    #[test]
    fn malformed_json_response_debug_body_is_omitted() {
        let body = br#"{"access_token":"leaked-token""#;
        let rendered = response_body_for_debug(false, "application/json", body);

        assert_eq!(rendered, "<unparseable json> len 30");
        assert!(!rendered.contains("leaked-token"));
    }
}
