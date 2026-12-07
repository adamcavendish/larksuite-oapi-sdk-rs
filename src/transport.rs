use std::future::Future;
use std::pin::Pin;

use http::header::{CONTENT_TYPE, HeaderValue, USER_AGENT as UA_HEADER};
use serde_json::Value;
use tracing::Instrument;

use crate::config::Config;
use crate::constants::{
    AccessTokenType, AppType, CUSTOM_REQUEST_ID, ERR_CODE_ACCESS_TOKEN_INVALID,
    ERR_CODE_APP_ACCESS_TOKEN_INVALID, ERR_CODE_APP_TICKET_INVALID,
    ERR_CODE_TENANT_ACCESS_TOKEN_INVALID, USER_AGENT,
};
use crate::error::LarkError;
use crate::req::{ApiReq, FormDataValue, ReqBody, RequestOption};
use crate::resp::{ApiResp, CodeError, CodeErrorInfo, RawResponse};
use crate::token::{AppTicketManager, TokenManager};

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SendMode {
    Standard,
    ResolvedAbsolute,
    WithoutReplay,
}

pub(crate) fn request<'a>(
    config: &'a Config,
    api_req: &'a ApiReq,
    option: &'a RequestOption,
) -> BoxFuture<'a, Result<ApiResp, LarkError>> {
    Box::pin(async move {
        let span = request_span(api_req);

        let token_type = span.in_scope(|| prepare_request(config, api_req, option))?;

        do_request(config, api_req, option, token_type)
            .instrument(span)
            .await
    })
}

pub(crate) fn request_stream<'a>(
    config: &'a Config,
    api_req: &'a ApiReq,
    option: &'a RequestOption,
) -> BoxFuture<'a, Result<StreamResp, LarkError>> {
    request_stream_with_error_limit(config, api_req, option, None)
}

pub(crate) fn request_stream_with_error_limit<'a>(
    config: &'a Config,
    api_req: &'a ApiReq,
    option: &'a RequestOption,
    error_limit: Option<usize>,
) -> BoxFuture<'a, Result<StreamResp, LarkError>> {
    Box::pin(async move {
        let span = request_span(api_req);

        let token_type = span.in_scope(|| prepare_request(config, api_req, option))?;

        do_request_stream(config, api_req, option, token_type, error_limit)
            .instrument(span)
            .await
    })
}

pub(crate) async fn request_typed<T: for<'de> serde::Deserialize<'de>>(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
) -> Result<(ApiResp, RawResponse<T>), LarkError> {
    let resp = request(config, api_req, option).await?;

    if option.file_download {
        return Ok((
            resp,
            RawResponse {
                code_error: CodeError::default(),
                data: None,
            },
        ));
    }

    let raw = resp.decode_json()?;
    Ok((resp, raw))
}

pub(crate) async fn request_typed_once<T: for<'de> serde::Deserialize<'de>>(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    mode: SendMode,
) -> Result<(ApiResp, RawResponse<T>), LarkError> {
    let resp = request_once(config, api_req, option, mode).await?;
    let raw = resp.decode_json()?;
    Ok((resp, raw))
}

pub(crate) async fn request_once(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    mode: SendMode,
) -> Result<ApiResp, LarkError> {
    let span = request_span(api_req);
    let token_type = span.in_scope(|| prepare_request(config, api_req, option))?;
    async {
        let credentials = resolve_credentials(config, option, token_type).await?;
        let mut attempt = option.clone();
        if attempt.dpop_binding.is_none() {
            attempt.dpop_binding = credentials.binding.clone();
        }
        raw_send_inner(
            config,
            api_req,
            &attempt,
            credentials.token.as_deref(),
            mode,
        )
        .await
    }
    .instrument(span)
    .await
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

fn request_span(api_req: &ApiReq) -> tracing::Span {
    tracing::info_span!(
        "lark.request",
        method = %api_req.http_method,
        path = %api_req.api_path,
    )
}

fn prepare_request(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
) -> Result<AccessTokenType, LarkError> {
    validate(config, api_req, option)?;
    Ok(determine_token_type(config, api_req, option))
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
            && (config.enable_token_cache || config.client_assertion_provider.is_some())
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

fn determine_token_type(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
) -> AccessTokenType {
    if api_req.supported_access_token_types.is_empty()
        || api_req
            .supported_access_token_types
            .contains(&AccessTokenType::None)
    {
        return AccessTokenType::None;
    }

    if config.client_assertion_provider.is_some() {
        if option.user_access_token.is_some()
            && api_req
                .supported_access_token_types
                .contains(&AccessTokenType::User)
        {
            return AccessTokenType::User;
        }
        if api_req
            .supported_access_token_types
            .contains(&AccessTokenType::Tenant)
        {
            return AccessTokenType::Tenant;
        }
        if api_req
            .supported_access_token_types
            .contains(&AccessTokenType::App)
        {
            return AccessTokenType::App;
        }
        return AccessTokenType::None;
    }

    if !config.enable_token_cache {
        if option.user_access_token.is_some() {
            return AccessTokenType::User;
        }
        if option.tenant_access_token.is_some() {
            return AccessTokenType::Tenant;
        }
        if option.app_access_token.is_some() {
            return AccessTokenType::App;
        }
        return AccessTokenType::None;
    }

    if option.user_access_token.is_some() {
        return AccessTokenType::User;
    }

    if api_req
        .supported_access_token_types
        .contains(&AccessTokenType::Tenant)
    {
        return AccessTokenType::Tenant;
    }
    if api_req
        .supported_access_token_types
        .contains(&AccessTokenType::App)
    {
        return AccessTokenType::App;
    }

    AccessTokenType::None
}

async fn do_request(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    token_type: AccessTokenType,
) -> Result<ApiResp, LarkError> {
    retry_request(config, option, token_type, |credentials| async move {
        let mut attempt = option.clone();
        if attempt.dpop_binding.is_none() {
            attempt.dpop_binding = credentials.binding.clone();
        }
        let resp = raw_send(
            config,
            api_req,
            &attempt,
            token_type,
            credentials.token.as_deref(),
        )
        .await?;
        classify_buffered_response(config, api_req, resp).await
    })
    .await
}

async fn classify_buffered_response(
    config: &Config,
    api_req: &ApiReq,
    resp: ApiResp,
) -> Result<RequestAttempt<ApiResp>, LarkError> {
    Ok(match response_retry_error(config, &resp).await {
        Some(LarkError::Api(error)) => {
            let resource = if is_spark_collaborator_path(&api_req.api_path) {
                "Spark collaborator"
            } else if is_spark_automation_path(&api_req.api_path) {
                "Spark automation trigger"
            } else {
                return Ok(RequestAttempt::Retry(LarkError::Api(error)));
            };
            // Retried token errors may bypass the resource's response decoder.
            RequestAttempt::Retry(
                CodeError {
                    code: error.code,
                    msg: format!("{resource} request rejected (HTTP {})", resp.status_code),
                    error: resp
                        .diagnostic_id()
                        .or_else(|| {
                            error
                                .error
                                .as_ref()?
                                .log_id
                                .as_deref()
                                .filter(|id| !id.trim().is_empty())
                        })
                        .map(|id| CodeErrorInfo {
                            log_id: Some(id.to_owned()),
                            ..Default::default()
                        }),
                }
                .into(),
            )
        }
        Some(err) => RequestAttempt::Retry(err),
        None => RequestAttempt::Done(resp),
    })
}

fn response_retry_error<'a>(
    config: &'a Config,
    resp: &'a ApiResp,
) -> BoxFuture<'a, Option<LarkError>> {
    Box::pin(async move {
        if !is_json_content_type(resp) || resp.raw_body.is_empty() {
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
            if let Some(id) = resp.log_id().or_else(|| resp.request_id()) {
                code_err
                    .error
                    .get_or_insert_with(Default::default)
                    .log_id
                    .get_or_insert_with(|| id.to_owned());
            }
            return Some(LarkError::Api(Box::new(code_err)));
        }

        None
    })
}

async fn do_request_stream(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    token_type: AccessTokenType,
    error_limit: Option<usize>,
) -> Result<StreamResp, LarkError> {
    retry_request(config, option, token_type, |credentials| async move {
        let mut attempt = option.clone();
        if attempt.dpop_binding.is_none() {
            attempt.dpop_binding = credentials.binding.clone();
        }
        let resp = if error_limit.is_some() {
            raw_send_stream_inner(
                config,
                api_req,
                &attempt,
                credentials.token.as_deref(),
                error_limit,
            )
            .await?
        } else {
            raw_send_stream(
                config,
                api_req,
                &attempt,
                token_type,
                credentials.token.as_deref(),
            )
            .await?
        };
        classify_stream_response(config, resp).await
    })
    .await
}

async fn classify_stream_response(
    config: &Config,
    resp: StreamResp,
) -> Result<RequestAttempt<StreamResp>, LarkError> {
    Ok(match response_retry_error(config, &resp.api_resp).await {
        Some(err) => RequestAttempt::Retry(err),
        None => RequestAttempt::Done(resp),
    })
}

enum RequestAttempt<T> {
    Done(T),
    Retry(LarkError),
}

async fn retry_request<T, F, Fut>(
    config: &Config,
    option: &RequestOption,
    token_type: AccessTokenType,
    mut send: F,
) -> Result<T, LarkError>
where
    F: FnMut(ResolvedCredentials) -> Fut,
    Fut: Future<Output = Result<RequestAttempt<T>, LarkError>>,
{
    let max_retries = config.max_retries;
    let mut last_err = None;

    for _ in 0..max_retries {
        let credentials = resolve_credentials(config, option, token_type).await?;
        match send(credentials).await {
            Ok(RequestAttempt::Done(value)) => return Ok(value),
            Ok(RequestAttempt::Retry(err)) => {
                last_err = Some(err);
                continue;
            }
            Err(e) => handle_request_error(e, &mut last_err)?,
        }
    }

    Err(last_err.unwrap_or(LarkError::MaxRetries))
}

fn handle_request_error(err: LarkError, last_err: &mut Option<LarkError>) -> Result<(), LarkError> {
    match err {
        LarkError::DialFailed(msg) => {
            *last_err = Some(LarkError::DialFailed(msg));
            Ok(())
        }
        LarkError::ServerTimeout(msg) => {
            *last_err = Some(LarkError::ServerTimeout(msg));
            Ok(())
        }
        e => Err(e),
    }
}

async fn resolve_bearer_token(
    config: &Config,
    option: &RequestOption,
    token_type: AccessTokenType,
) -> Result<Option<String>, LarkError> {
    token_resolver(config)
        .resolve(config, option, token_type)
        .await
}

#[derive(Clone)]
struct ResolvedCredentials {
    token: Option<String>,
    binding: Option<crate::dpop::DPoPBinding>,
}

async fn resolve_credentials(
    config: &Config,
    option: &RequestOption,
    token_type: AccessTokenType,
) -> Result<ResolvedCredentials, LarkError> {
    if token_type == AccessTokenType::Tenant
        && config.client_assertion_provider.is_some()
        && option.tenant_access_token.is_none()
    {
        let issued = TokenManager::new(config.token_cache.clone())
            .get_client_assertion_tenant_token(config, option.tenant_key.as_deref())
            .await?;
        return Ok(ResolvedCredentials {
            token: Some(issued.access_token),
            binding: if config.dpop_mode == crate::dpop::DPoPMode::Disabled {
                None
            } else {
                issued.dpop_binding
            },
        });
    }
    let token = resolve_bearer_token(config, option, token_type).await?;
    Ok(ResolvedCredentials {
        token,
        binding: None,
    })
}

enum TokenResolver {
    ClientAssertion,
    Direct,
    Cached,
}

fn token_resolver(config: &Config) -> TokenResolver {
    if config.client_assertion_provider.is_some() {
        TokenResolver::ClientAssertion
    } else if !config.enable_token_cache {
        TokenResolver::Direct
    } else {
        TokenResolver::Cached
    }
}

impl TokenResolver {
    async fn resolve(
        self,
        config: &Config,
        option: &RequestOption,
        token_type: AccessTokenType,
    ) -> Result<Option<String>, LarkError> {
        match self {
            Self::ClientAssertion => {
                resolve_client_assertion_token(config, option, token_type).await
            }
            Self::Direct => resolve_direct_token(option, token_type),
            Self::Cached => resolve_cached_token(config, option, token_type).await,
        }
    }
}

async fn resolve_client_assertion_token(
    config: &Config,
    option: &RequestOption,
    token_type: AccessTokenType,
) -> Result<Option<String>, LarkError> {
    match token_type {
        AccessTokenType::User => Ok(option.user_access_token.clone()),
        AccessTokenType::Tenant => {
            if option.tenant_access_token.is_some() {
                return Ok(option.tenant_access_token.clone());
            }
            let tm = TokenManager::new(config.token_cache.clone());
            let token = tm
                .get_tenant_access_token(config, option.tenant_key.as_deref(), None)
                .await?;
            Ok(Some(token))
        }
        AccessTokenType::None => Ok(None),
        AccessTokenType::App => Err(LarkError::ClientAssertion(
            "AppAccessToken APIs are not available in ClientAssertion mode".to_string(),
        )),
    }
}

fn resolve_direct_token(
    option: &RequestOption,
    token_type: AccessTokenType,
) -> Result<Option<String>, LarkError> {
    match token_type {
        AccessTokenType::User => Ok(option.user_access_token.clone()),
        AccessTokenType::Tenant => Ok(option.tenant_access_token.clone()),
        AccessTokenType::App => Ok(option.app_access_token.clone()),
        AccessTokenType::None => Ok(None),
    }
}

async fn resolve_cached_token(
    config: &Config,
    option: &RequestOption,
    token_type: AccessTokenType,
) -> Result<Option<String>, LarkError> {
    match token_type {
        AccessTokenType::User => Ok(option.user_access_token.clone()),
        AccessTokenType::App => {
            let tm = TokenManager::new(config.token_cache.clone());
            let token = tm
                .get_app_access_token(config, option.app_ticket.as_deref())
                .await?;
            Ok(Some(token))
        }
        AccessTokenType::Tenant => {
            let tm = TokenManager::new(config.token_cache.clone());
            let token = tm
                .get_tenant_access_token(
                    config,
                    option.tenant_key.as_deref(),
                    option.app_ticket.as_deref(),
                )
                .await?;
            Ok(Some(token))
        }
        AccessTokenType::None => Ok(None),
    }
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
    _token_type: AccessTokenType,
    bearer_token: Option<&str>,
) -> Result<ApiResp, LarkError> {
    raw_send_inner(config, api_req, option, bearer_token, SendMode::Standard).await
}

pub(crate) async fn raw_send_stream(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    _token_type: AccessTokenType,
    bearer_token: Option<&str>,
) -> Result<StreamResp, LarkError> {
    raw_send_stream_inner(config, api_req, option, bearer_token, None).await
}

struct ReceivedResponse {
    full_url: String,
    status_code: u16,
    header: http::HeaderMap,
    response: aioduct::Response,
}

fn receive_response<'a>(
    config: &'a Config,
    api_req: &'a ApiReq,
    option: &'a RequestOption,
    bearer_token: Option<&'a str>,
    mode: SendMode,
) -> BoxFuture<'a, Result<ReceivedResponse, LarkError>> {
    Box::pin(async move {
        let (full_url, response) =
            send_http_response(config, api_req, option, bearer_token, mode).await?;
        let status = response.status();
        // The non-replaying client never follows redirects. Collaborator calls
        // pass this response to their decoder so it can retain diagnostic IDs.
        if mode == SendMode::WithoutReplay
            && status.is_redirection()
            && !is_spark_collaborator_path(&api_req.api_path)
        {
            return Err(LarkError::Http(aioduct::Error::Status(status)));
        }
        let status_code = status.as_u16();
        if let Err(error) = check_status_errors(api_req, status_code, response.headers()) {
            if is_spark_collaborator_path(&api_req.api_path)
                || (api_req.http_method == http::Method::GET
                    && (is_spark_openapi_key_path(&api_req.api_path)
                        || is_spark_automation_path(&api_req.api_path)))
            {
                return Err(
                    sensitive_gateway_diagnostics(error, response, config.req_timeout).await,
                );
            }
            return Err(error);
        }

        Ok(ReceivedResponse {
            full_url,
            status_code,
            header: response.headers().clone(),
            response,
        })
    })
}

async fn raw_send_inner(
    config: &Config,
    api_req: &ApiReq,
    option: &RequestOption,
    bearer_token: Option<&str>,
    mode: SendMode,
) -> Result<ApiResp, LarkError> {
    let ReceivedResponse {
        full_url,
        status_code,
        header,
        response,
    } = receive_response(config, api_req, option, bearer_token, mode).await?;
    let mut api_resp = ApiResp {
        status_code,
        header,
        raw_body: Vec::new(),
    };
    api_resp.raw_body = match response.bytes().await {
        Ok(body) => body.to_vec(),
        Err(_) if is_spark_automation_path(&api_req.api_path) => {
            return Err(api_resp.invalid_sensitive_response(
                "Spark automation trigger",
                "failed to read response body",
            ));
        }
        Err(_)
            if mode == SendMode::WithoutReplay && is_spark_collaborator_path(&api_req.api_path) =>
        {
            return Err(api_resp
                .invalid_sensitive_response("Spark collaborator", "failed to read response body"));
        }
        Err(error) => return Err(LarkError::Http(error)),
    };

    log_buffered_response(
        config,
        &full_url,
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
    error_limit: Option<usize>,
) -> Result<StreamResp, LarkError> {
    let ReceivedResponse {
        full_url,
        status_code,
        header,
        response,
    } = receive_response(config, api_req, option, bearer_token, SendMode::Standard).await?;

    if !(200..300).contains(&status_code) && is_json_header(&header) {
        let raw_body = if let Some(limit) = error_limit {
            let mut body = StreamBody::streaming(response.into_bytes_stream());
            let mut bytes = Vec::new();
            while bytes.len() < limit {
                let Some(chunk) = body.next_chunk().await? else {
                    break;
                };
                bytes.extend_from_slice(&chunk[..chunk.len().min(limit - bytes.len())]);
            }
            bytes
        } else {
            response.bytes().await.map_err(LarkError::Http)?.to_vec()
        };
        log_buffered_response(config, &full_url, status_code, &header, &raw_body);

        return Ok(StreamResp {
            api_resp: ApiResp {
                status_code,
                header,
                raw_body: raw_body.clone(),
            },
            body: StreamBody::replay(bytes::Bytes::from(raw_body)),
        });
    }

    log_stream_response(config, &full_url, status_code);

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
    mode: SendMode,
) -> Result<(String, aioduct::Response), LarkError> {
    let full_url = if mode == SendMode::ResolvedAbsolute {
        api_req.api_path.clone()
    } else {
        let full_url = build_url(config, api_req);
        crate::url_resolver::resolve(config.platform_url_resolver.as_ref(), &full_url)?
    };
    let diagnostic_url = crate::url_resolver::diagnostic_url(&full_url);
    let has_dpop = config.default_headers.contains_key("dpop")
        || option.dpop_binding.is_some()
        || option
            .headers
            .as_ref()
            .is_some_and(|headers| headers.contains_key("dpop"));
    let client = if mode == SendMode::WithoutReplay {
        &config.non_replaying_http_client
    } else if has_dpop && config.platform_url_resolver.is_some() {
        &config.dpop_http_client
    } else {
        &config.http_client
    };
    let mut builder = client
        .request(api_req.http_method.clone(), &full_url)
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
        let proof = binding.proof(api_req.http_method.as_str(), &full_url, now)?;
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
        let sensitive_endpoint =
            config.platform_url_resolver.is_some() || is_sensitive_log_endpoint(&full_url);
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

    let response = builder.send().await.map_err(|e| {
        let url = crate::url_resolver::diagnostic_url(&e.url().to_string());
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

    Ok((full_url, response))
}

fn check_status_errors(
    api_req: &ApiReq,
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
            path = %api_req.api_path,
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
            path = %api_req.api_path,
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
    full_url: &str,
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
            let body_str = response_body_for_debug(full_url, content_type, raw_body);
            tracing::debug!(
                status = status_code,
                url = %crate::url_resolver::diagnostic_url(full_url),
                body = %body_str,
                "lark.response"
            );
        } else {
            tracing::debug!(status = status_code, url = %crate::url_resolver::diagnostic_url(full_url), "lark.response");
        }
    }
}

fn log_stream_response(config: &Config, full_url: &str, status_code: u16) {
    let enabled = config
        .log_level
        .is_none_or(|lvl| lvl <= tracing::Level::DEBUG);
    if enabled {
        if config.log_req_at_debug {
            tracing::debug!(
                status = status_code,
                url = %crate::url_resolver::diagnostic_url(full_url),
                body = "<streaming body>",
                "lark.response"
            );
        } else {
            tracing::debug!(status = status_code, url = %crate::url_resolver::diagnostic_url(full_url), "lark.response");
        }
    }
}

fn response_body_for_debug<'a>(
    raw_url: &str,
    content_type: &str,
    raw_body: &'a [u8],
) -> std::borrow::Cow<'a, str> {
    if is_sensitive_log_endpoint(raw_url) {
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

fn is_sensitive_log_endpoint(raw_url: &str) -> bool {
    let path = url::Url::parse(raw_url)
        .ok()
        .map(|url| url.path().to_string())
        .unwrap_or_else(|| raw_url.split('?').next().unwrap_or(raw_url).to_string());

    matches!(
        path.as_str(),
        crate::constants::OAUTH_TOKEN_URL_PATH
            | crate::constants::USER_OAUTH_TOKEN_URL_PATH
            | crate::constants::DEVICE_AUTHORIZATION_URL_PATH
            | crate::constants::TOKEN_REVOCATION_URL_PATH
            | crate::constants::APP_ACCESS_TOKEN_INTERNAL_URL_PATH
            | crate::constants::APP_ACCESS_TOKEN_URL_PATH
            | crate::constants::TENANT_ACCESS_TOKEN_INTERNAL_URL_PATH
            | crate::constants::TENANT_ACCESS_TOKEN_URL_PATH
            | crate::constants::APPLY_APP_TICKET_PATH
    ) || is_spark_openapi_key_path(&path)
        || is_spark_collaborator_path(&path)
        || is_spark_automation_path(&path)
}

fn spark_app_subpath(path: &str) -> Option<&str> {
    path.rsplit_once("/open-apis/spark/v1/apps/")
        .and_then(|(_, app_path)| app_path.split_once('/'))
        .map(|(_, subpath)| subpath)
}

fn is_spark_openapi_key_path(path: &str) -> bool {
    spark_app_subpath(path)
        .is_some_and(|path| path == "oapi_apikeys" || path.starts_with("oapi_apikeys/"))
}

fn is_spark_automation_path(path: &str) -> bool {
    spark_app_subpath(path).is_some_and(|path| path == "triggers" || path.starts_with("triggers/"))
}

fn is_spark_collaborator_path(path: &str) -> bool {
    matches!(
        spark_app_subpath(path),
        Some("members" | "members/remove" | "member-settings")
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
    async fn response_retry_error_requires_buffered_json_token_error() {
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
            response_retry_error(&config, &token_error).await,
            Some(LarkError::Api(_))
        ));

        let empty_body = ApiResp {
            status_code: 401,
            header,
            raw_body: Vec::new(),
        };
        assert!(response_retry_error(&config, &empty_body).await.is_none());
    }

    #[test]
    fn detects_sensitive_token_log_endpoints() {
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
            "/open-apis/auth/v3/tenant_access_token"
        ));
        assert!(is_sensitive_log_endpoint(
            "/open-apis/auth/v3/app_ticket/resend"
        ));
        assert!(!is_sensitive_log_endpoint(
            "https://open.feishu.cn/open-apis/im/v1/messages"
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
        let rendered =
            response_body_for_debug("/open-apis/im/v1/messages", "application/json", body);

        assert_eq!(rendered, "<unparseable json> len 30");
        assert!(!rendered.contains("leaked-token"));
    }
}
