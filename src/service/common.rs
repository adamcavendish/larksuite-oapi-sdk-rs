use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;

use serde::de::IgnoredAny;

pub use crate::config::Config;
pub use crate::constants::AccessTokenType;
use crate::error::LarkError;
pub use crate::req::{ApiReq, ReqBody, RequestOption};
pub use crate::resp::{ApiResp, CodeError, RawResponse};
use crate::transport::{self, ReplayPolicy, RequestPolicy, SensitiveResource};

type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Custom authorization would override the selected token.
pub(crate) fn validate_authorization(
    config: &Config,
    option: &RequestOption,
) -> Result<(), LarkError> {
    if config
        .default_headers()
        .contains_key(http::header::AUTHORIZATION)
        || option
            .headers
            .as_ref()
            .is_some_and(|h| h.contains_key(http::header::AUTHORIZATION))
    {
        return Err(LarkError::conflict(
            "Authorization",
            "Authorization cannot override the selected access token",
        ));
    }
    Ok(())
}

pub(crate) fn validate_json_options(
    config: &Config,
    option: &RequestOption,
) -> Result<(), LarkError> {
    validate_authorization(config, option)?;
    validate_json_response_mode(option)
}

/// Download mode can bypass both HTTP status and JSON envelope checks.
fn validate_json_response_mode(option: &RequestOption) -> Result<(), LarkError> {
    if option.file_download {
        return Err(LarkError::unsupported(
            "file_download",
            "JSON responses do not support file_download",
        ));
    }
    Ok(())
}

pub(crate) fn validate_user_json(config: &Config, option: &RequestOption) -> Result<(), LarkError> {
    if option
        .user_access_token
        .as_deref()
        .is_none_or(|token| token.trim().is_empty())
    {
        return Err(LarkError::missing(
            "user_access_token",
            "a user access token is required",
        ));
    }
    validate_json_options(config, option)
}

pub(crate) fn validate_tenant_json(
    config: &Config,
    option: &RequestOption,
) -> Result<(), LarkError> {
    validate_json_options(config, option)?;
    validate_tenant_token(config, option)
}

pub(crate) fn validate_tenant(config: &Config, option: &RequestOption) -> Result<(), LarkError> {
    validate_authorization(config, option)?;
    validate_tenant_token(config, option)
}

fn validate_tenant_token(config: &Config, option: &RequestOption) -> Result<(), LarkError> {
    if option
        .tenant_access_token
        .as_deref()
        .map_or(!transport::uses_managed_tokens(config), |token| {
            token.trim().is_empty()
        })
    {
        return Err(LarkError::missing(
            "tenant_access_token",
            "a tenant access token is required",
        ));
    }
    Ok(())
}

pub(crate) fn validate_user_or_tenant_json(
    config: &Config,
    option: &RequestOption,
) -> Result<(), LarkError> {
    validate_json_options(config, option)?;
    validate_user_or_tenant_token(config, option)
}

pub(crate) fn validate_user_or_tenant(
    config: &Config,
    option: &RequestOption,
) -> Result<(), LarkError> {
    validate_authorization(config, option)?;
    validate_user_or_tenant_token(config, option)
}

fn validate_user_or_tenant_token(config: &Config, option: &RequestOption) -> Result<(), LarkError> {
    if transport::explicit_user_or_tenant_token(option)
        .map_or(!transport::uses_managed_tokens(config), |t| {
            t.trim().is_empty()
        })
    {
        return Err(LarkError::missing(
            "access_token",
            "a user or tenant access token is required",
        ));
    }
    Ok(())
}

pub(crate) fn validate_path_id(name: &'static str, value: &str) -> Result<(), LarkError> {
    if matches!(value.trim(), "" | "." | "..") {
        return Err(LarkError::invalid_parameter(name));
    }
    Ok(())
}

/// Bare resource tokens exclude path delimiters, escapes and invisible characters.
pub(crate) fn is_unsafe_token_char(c: char) -> bool {
    c.is_control()
        || c.is_whitespace()
        || matches!(c, '/' | '\\' | '?' | '#' | '%' | '\u{200b}'..='\u{200d}' |
                    '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
}

pub(crate) trait QueryValue {
    fn set_query(self, req: &mut ApiReq, key: &str);
}

pub(crate) trait FromRawResponse<T> {
    fn from_raw_response(api_resp: ApiResp, raw: RawResponse<T>) -> Self;
}

pub(crate) trait FromV2Response<T> {
    fn from_v2_response(api_resp: ApiResp, code_error: Option<CodeError>, data: Option<T>) -> Self;
}

impl<T: QueryValue> QueryValue for Option<T> {
    fn set_query(self, req: &mut ApiReq, key: &str) {
        if let Some(value) = self {
            value.set_query(req, key);
        }
    }
}

impl QueryValue for &str {
    fn set_query(self, req: &mut ApiReq, key: &str) {
        req.query_params.set(key, self);
    }
}

impl QueryValue for String {
    fn set_query(self, req: &mut ApiReq, key: &str) {
        req.query_params.set(key, self);
    }
}

impl QueryValue for &String {
    fn set_query(self, req: &mut ApiReq, key: &str) {
        req.query_params.set(key, self);
    }
}

macro_rules! impl_query_value_to_string {
    ($($ty:ty),* $(,)?) => {
        $(
            impl QueryValue for $ty {
                fn set_query(self, req: &mut ApiReq, key: &str) {
                    req.query_params.set(key, self.to_string());
                }
            }
        )*
    };
}

impl_query_value_to_string!(bool, i32, i64, u32, u64, usize);

#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct PageQuery<'a> {
    pub page_size: Option<i32>,
    pub page_token: Option<&'a str>,
}

impl<'a> PageQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_parts(page_size: Option<i32>, page_token: Option<&'a str>) -> Self {
        Self {
            page_size,
            page_token,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page_token = value.into();
        self
    }
}

pub(crate) struct RestRequest<'a> {
    config: &'a Config,
    api_req: ApiReq,
    option: &'a RequestOption,
    file_upload: bool,
    policy: RequestPolicy,
}

impl<'a> RestRequest<'a> {
    pub(crate) fn new(
        config: &'a Config,
        method: http::Method,
        path: impl Into<String>,
        supported_access_token_types: Vec<AccessTokenType>,
        option: &'a RequestOption,
    ) -> Self {
        let mut api_req = ApiReq::new(method, path);
        api_req.supported_access_token_types = supported_access_token_types;
        Self::from_api_req(config, api_req, option)
    }

    pub(crate) fn from_api_req(
        config: &'a Config,
        api_req: ApiReq,
        option: &'a RequestOption,
    ) -> Self {
        Self {
            config,
            policy: RequestPolicy::for_request(config, &api_req),
            api_req,
            option,
            file_upload: false,
        }
    }

    /// Check local options before reading a potentially remote upload source.
    pub(crate) fn validate_options(&self) -> Result<(), LarkError> {
        transport::validate_options(self.config, &self.api_req, self.option, self.policy)
    }

    /// Send the resource request once, without retries or redirects.
    pub(crate) fn without_replay(mut self) -> Self {
        self.policy.replay = ReplayPolicy::Never;
        self
    }

    /// Keep SDK retries on the original request, without HTTP redirects.
    pub(crate) fn retry_same_request(mut self) -> Self {
        self.policy.replay = ReplayPolicy::SameRequest;
        self
    }

    pub(crate) fn sensitive(mut self, resource: SensitiveResource) -> Self {
        self.policy.sensitive = Some(resource);
        self
    }

    pub(crate) fn file_upload(mut self) -> Self {
        self.file_upload = true;
        self
    }

    pub(crate) fn query<T: QueryValue>(mut self, key: &str, value: T) -> Self {
        value.set_query(&mut self.api_req, key);
        self
    }

    pub(crate) fn path_param(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.api_req.path_params.set(key, value);
        self
    }

    pub(crate) fn query_values<I, T>(mut self, key: &str, values: Option<I>) -> Self
    where
        I: IntoIterator<Item = T>,
        T: ToString,
    {
        if let Some(values) = values {
            for value in values {
                self.api_req.query_params.add(key, value.to_string());
            }
        }
        self
    }

    pub(crate) fn page_query(self, page: PageQuery<'_>) -> Self {
        self.query("page_size", page.page_size)
            .query("page_token", page.page_token)
    }

    pub(crate) fn json_body<T: serde::Serialize>(mut self, body: &T) -> Result<Self, LarkError> {
        self.api_req.body = Some(ReqBody::json(body)?);
        Ok(self)
    }

    pub(crate) fn form_body(mut self, fields: Vec<crate::req::FormDataField>) -> Self {
        self.api_req.body = Some(ReqBody::FormData(fields));
        self
    }

    pub(crate) fn send<T>(self) -> BoxFuture<'a, Result<(ApiResp, RawResponse<T>), LarkError>>
    where
        T: for<'de> serde::Deserialize<'de> + Send + 'a,
    {
        self.send_envelope(transport::EnvelopeMode::Required)
    }

    pub(super) fn send_envelope<T>(
        self,
        mode: transport::EnvelopeMode,
    ) -> BoxFuture<'a, Result<(ApiResp, RawResponse<T>), LarkError>>
    where
        T: for<'de> serde::Deserialize<'de> + Send + 'a,
    {
        Box::pin(async move {
            validate_json_response_mode(self.option)?;
            let mut option;
            let request_option = if self.file_upload {
                option = self.option.clone();
                option.file_upload = true;
                &option
            } else {
                self.option
            };
            transport::request_typed::<T>(
                self.config,
                &self.api_req,
                request_option,
                self.policy,
                mode,
            )
            .await
        })
    }

    pub(crate) async fn send_response<T, R>(self) -> Result<R, LarkError>
    where
        T: for<'de> serde::Deserialize<'de> + Send + 'a,
        R: FromRawResponse<T>,
    {
        let (api_resp, raw) = self.send::<T>().await?;
        Ok(R::from_raw_response(api_resp, raw))
    }

    /// Some successful edits return either a full envelope or no body at all.
    pub(crate) async fn send_optional_response<T, R>(self) -> Result<R, LarkError>
    where
        T: for<'de> serde::Deserialize<'de> + Send + 'a,
        R: FromRawResponse<T>,
    {
        let (response, raw) = self
            .send_envelope::<T>(transport::EnvelopeMode::AllowEmpty)
            .await?;
        Ok(R::from_raw_response(response, raw))
    }

    pub(crate) async fn send_v2<T: for<'de> serde::Deserialize<'de> + Send + 'a>(
        self,
    ) -> Result<(ApiResp, Option<CodeError>, Option<T>), LarkError> {
        let (api_resp, raw) = self.send::<T>().await?;
        Ok(parse_v2(api_resp, raw))
    }

    pub(crate) async fn send_v2_response<T, R>(self) -> Result<R, LarkError>
    where
        T: for<'de> serde::Deserialize<'de> + Send + 'a,
        R: FromV2Response<T>,
    {
        let (api_resp, code_error, data) = self.send_v2::<T>().await?;
        Ok(R::from_v2_response(api_resp, code_error, data))
    }

    pub(crate) async fn send_empty(self) -> Result<EmptyResp, LarkError> {
        let (response, raw) = self
            .send_envelope::<IgnoredAny>(transport::EnvelopeMode::AllowEmpty)
            .await?;
        Ok(EmptyResp::from_raw_response(response, raw))
    }

    pub(crate) async fn send_empty_v2(self) -> Result<EmptyRespV2, LarkError> {
        let (response, raw) = self
            .send_envelope::<IgnoredAny>(transport::EnvelopeMode::AllowEmpty)
            .await?;
        let (response, code_error, data) = parse_v2(response, raw);
        Ok(EmptyRespV2::from_v2_response(response, code_error, data))
    }

    pub(crate) async fn send_raw(self) -> Result<ApiResp, LarkError> {
        transport::request(self.config, &self.api_req, self.option, self.policy).await
    }

    pub(crate) async fn send_json(self) -> Result<JsonResp, LarkError> {
        self.send_v2_response::<crate::JsonValue, JsonResp>().await
    }

    pub(crate) async fn download(self) -> Result<DownloadResp, LarkError> {
        let mut option = self.option.clone();
        option.file_download = true;
        let api_resp = transport::request(self.config, &self.api_req, &option, self.policy).await?;
        let file_name = api_resp.file_name_by_header();
        let data = api_resp.raw_body.clone();
        Ok(DownloadResp {
            api_resp,
            file_name,
            data,
        })
    }

    /// These endpoints return a complete file only on HTTP 200. Keep partial
    /// responses and platform errors out of the bytes callers save.
    pub(crate) async fn download_checked(
        self,
        resource: SensitiveResource,
    ) -> Result<DownloadResp, LarkError> {
        let download = self.sensitive(resource).download().await?;
        let response = &download.api_resp;
        // File contents can themselves resemble an error envelope. Only inspect JSON
        // on HTTP 200 when the server explicitly labels the response as JSON.
        let json = response
            .header
            .get(http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"));
        if (response.status_code != 200 || json)
            && let Err(error @ LarkError::Api(_)) =
                response.decode_json_for::<IgnoredAny>(Some(resource))
        {
            return Err(error);
        }
        if response.status_code != 200 {
            return Err(response.status_error());
        }
        Ok(download)
    }

    pub(crate) async fn send_event_stream(self) -> Result<transport::StreamResp, LarkError> {
        transport::request_stream(
            self.config,
            &self.api_req,
            self.option,
            self.policy,
            transport::StreamMode::Events,
        )
        .await
    }

    pub(crate) async fn download_stream(self) -> Result<DownloadStreamResp, LarkError> {
        self.download_stream_with_error_limit(None).await
    }

    pub(crate) async fn download_stream_with_error_limit(
        self,
        error_limit: Option<usize>,
    ) -> Result<DownloadStreamResp, LarkError> {
        let mut option = self.option.clone();
        option.file_download = true;
        let stream_resp = transport::request_stream(
            self.config,
            &self.api_req,
            &option,
            self.policy,
            transport::StreamMode::Download { error_limit },
        )
        .await?;
        let file_name = stream_resp.api_resp.file_name_by_header();
        let content_length = stream_resp.api_resp.content_length();

        Ok(DownloadStreamResp {
            api_resp: stream_resp.api_resp,
            file_name,
            content_length,
            body: DownloadBody {
                inner: stream_resp.body,
            },
        })
    }
}

pub fn parse_v2<T>(
    api_resp: ApiResp,
    raw: RawResponse<T>,
) -> (ApiResp, Option<CodeError>, Option<T>) {
    if raw.code_error.code != 0 {
        (api_resp, Some(raw.code_error), None)
    } else {
        (api_resp, None, raw.data)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PageIteratorState<T> {
    next_page_token: Option<String>,
    request_page_token: Option<String>,
    items: VecDeque<T>,
    started: bool,
    exhausted: bool,
    limit: Option<usize>,
    emitted: usize,
}

#[derive(Debug)]
pub(crate) struct PageIteratorPage<T> {
    items: Option<Vec<T>>,
    page_token: Option<String>,
    has_more: Option<bool>,
}

impl<T> PageIteratorPage<T> {
    pub(crate) fn new(
        items: Option<Vec<T>>,
        page_token: Option<String>,
        has_more: Option<bool>,
    ) -> Self {
        Self {
            items,
            page_token,
            has_more,
        }
    }
}

impl<T> Default for PageIteratorState<T> {
    fn default() -> Self {
        Self {
            next_page_token: None,
            request_page_token: None,
            items: VecDeque::new(),
            started: false,
            exhausted: false,
            limit: None,
            emitted: 0,
        }
    }
}

impl<T> PageIteratorState<T> {
    pub(crate) fn limit(mut self, limit: usize) -> Self {
        self.limit = (limit > 0).then_some(limit);
        self
    }

    pub(crate) fn with_page_token(mut self, page_token: Option<String>) -> Self {
        self.request_page_token = page_token;
        self.started = self.request_page_token.is_some();
        self.exhausted = false;
        self
    }

    pub(crate) fn next_page_token(&self) -> Option<&str> {
        self.next_page_token.as_deref()
    }

    pub(crate) fn page_token_for_request(&self) -> Option<&str> {
        if self.started {
            self.request_page_token
                .as_deref()
                .or(self.next_page_token.as_deref())
        } else {
            None
        }
    }

    pub(crate) fn pop(&mut self) -> Option<T> {
        if self.limit.is_some_and(|limit| self.emitted >= limit) {
            return None;
        }
        let item = self.items.pop_front()?;
        self.emitted += 1;
        Some(item)
    }

    pub(crate) fn should_fetch(&self) -> bool {
        self.limit.is_none_or(|limit| self.emitted < limit)
            && self.items.is_empty()
            && !self.exhausted
            && (!self.started
                || self.request_page_token.is_some()
                || self.next_page_token.is_some())
    }

    pub(crate) fn accept_page(
        &mut self,
        items: Option<Vec<T>>,
        page_token: Option<String>,
        has_more: Option<bool>,
    ) -> Result<(), LarkError> {
        if has_more == Some(true)
            && items.as_ref().is_some_and(|items| !items.is_empty())
            && page_token.is_some()
            && page_token.as_deref() == self.page_token_for_request()
        {
            self.exhausted = true;
            return Err(LarkError::RepeatedPageToken);
        }

        let prev_page_token = self.next_page_token.take();
        self.started = true;
        self.request_page_token = None;
        self.items = items.unwrap_or_default().into();
        self.next_page_token = if self.items.is_empty() {
            prev_page_token
        } else {
            page_token
        };
        self.exhausted =
            self.items.is_empty() || !has_more.unwrap_or(false) || self.next_page_token.is_none();
        Ok(())
    }

    pub(crate) async fn next_page<F, Fut>(&mut self, fetch: F) -> Result<Option<T>, LarkError>
    where
        F: FnOnce(Option<String>) -> Fut,
        Fut: Future<Output = Result<PageIteratorPage<T>, LarkError>>,
    {
        if let Some(item) = self.pop() {
            return Ok(Some(item));
        }
        if !self.should_fetch() {
            return Ok(None);
        }

        let page_token = self.page_token_for_request().map(ToOwned::to_owned);
        let page = fetch(page_token).await?;
        self.accept_page(page.items, page.page_token, page.has_more)?;
        Ok(self.pop())
    }
}

macro_rules! page_iterator_next {
    ($state:expr, $page_token:ident, $fetch:block) => {{
        if let Some(item) = $state.pop() {
            return Ok(Some(item));
        }
        if !$state.should_fetch() {
            return Ok(None);
        }

        let $page_token = $state.page_token_for_request();
        let page: Result<(Option<Vec<_>>, Option<String>, Option<bool>), LarkError> = $fetch;
        let (items, page_token, has_more) = page?;
        $state.accept_page(items, page_token, has_more)?;
        Ok($state.pop())
    }};
}

pub(crate) use page_iterator_next;

macro_rules! impl_page_iterator_controls {
    ($iter:ident) => {
        impl<'a> $iter<'a> {
            pub fn limit(mut self, limit: usize) -> Self {
                self.state = self.state.limit(limit);
                self
            }

            pub fn page_token(mut self, page_token: impl Into<String>) -> Self {
                self.state = self.state.with_page_token(Some(page_token.into()));
                self
            }

            pub fn next_page_token(&self) -> Option<&str> {
                self.state.next_page_token()
            }
        }
    };
}

pub(crate) use impl_page_iterator_controls;

#[derive(Clone)]
#[non_exhaustive]
pub struct EmptyResp {
    pub api_resp: ApiResp,
    pub code_error: CodeError,
}

redacted_debug!(EmptyResp, api_resp);

impl EmptyResp {
    pub fn success(&self) -> bool {
        self.code_error.success()
    }
}

impl<T> FromRawResponse<T> for EmptyResp {
    fn from_raw_response(api_resp: ApiResp, raw: RawResponse<T>) -> Self {
        Self {
            api_resp,
            code_error: raw.code_error,
        }
    }
}

#[derive(Clone)]
#[non_exhaustive]
pub struct DownloadResp {
    pub api_resp: ApiResp,
    pub file_name: Option<String>,
    pub data: Vec<u8>,
}

redacted_debug!(DownloadResp, api_resp);

#[non_exhaustive]
pub struct DownloadStreamResp {
    /// HTTP metadata available before the body is consumed.
    ///
    /// The streaming path does not pre-read 2xx JSON bodies to discover Lark
    /// code errors, because doing so would either buffer the download or expose
    /// metadata for a response that may later be retried. Non-success JSON
    /// responses may still be buffered to preserve token-refresh retries.
    pub api_resp: ApiResp,
    pub file_name: Option<String>,
    pub content_length: Option<u64>,
    pub body: DownloadBody,
}

redacted_debug!(DownloadStreamResp, api_resp);

pub struct DownloadBody {
    inner: transport::StreamBody,
}

redacted_debug!(DownloadBody);

impl DownloadBody {
    pub async fn next_chunk(&mut self) -> Result<Option<bytes::Bytes>, LarkError> {
        self.inner.next_chunk().await
    }
}

#[derive(Clone)]
#[non_exhaustive]
pub struct EmptyRespV2 {
    pub api_resp: ApiResp,
    pub code_error: Option<CodeError>,
}

redacted_debug!(EmptyRespV2, api_resp);

impl EmptyRespV2 {
    pub fn success(&self) -> bool {
        self.code_error.as_ref().is_none_or(|e| e.code == 0)
    }
}

impl<T> FromV2Response<T> for EmptyRespV2 {
    fn from_v2_response(
        api_resp: ApiResp,
        code_error: Option<CodeError>,
        _data: Option<T>,
    ) -> Self {
        Self {
            api_resp,
            code_error,
        }
    }
}

#[derive(Clone)]
#[non_exhaustive]
pub struct JsonResp {
    pub api_resp: ApiResp,
    pub code_error: Option<CodeError>,
    pub data: Option<crate::JsonValue>,
}

redacted_debug!(JsonResp, api_resp);

impl JsonResp {
    /// Require a non-null payload, preserving empty objects, lists and strings.
    pub fn into_data(self) -> Result<crate::JsonValue, LarkError> {
        self.data.ok_or_else(|| self.api_resp.missing_field("data"))
    }

    pub fn success(&self) -> bool {
        self.code_error.as_ref().is_none_or(|e| e.code == 0)
    }
}

impl FromV2Response<crate::JsonValue> for JsonResp {
    fn from_v2_response(
        api_resp: ApiResp,
        code_error: Option<CodeError>,
        data: Option<crate::JsonValue>,
    ) -> Self {
        Self {
            api_resp,
            code_error,
            data,
        }
    }
}

pub async fn request_json(
    config: &Config,
    method: http::Method,
    path: impl Into<String>,
    supported_access_token_types: Vec<AccessTokenType>,
    body: Option<&crate::JsonValue>,
    option: &RequestOption,
) -> Result<JsonResp, LarkError> {
    let request = RestRequest::new(config, method, path, supported_access_token_types, option);
    let request = if let Some(body) = body {
        request.json_body(body)?
    } else {
        request
    };
    request.send_json().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_resources_can_be_declared_or_inferred_from_compatibility_requests() {
        let config = Config::new("app", "secret");
        let option = RequestOption::default();
        let write = RestRequest::new(
            &config,
            http::Method::POST,
            "/gateway/write",
            vec![AccessTokenType::User],
            &option,
        )
        .sensitive(SensitiveResource::Collaborator)
        .without_replay();
        assert_eq!(
            write.policy.sensitive,
            Some(SensitiveResource::Collaborator)
        );
        assert!(write.policy.replay == ReplayPolicy::Never);

        for (route, expected) in [
            ("members/remove", Some(SensitiveResource::Collaborator)),
            ("member-settings", Some(SensitiveResource::Collaborator)),
            ("triggers/:name", Some(SensitiveResource::AutomationTrigger)),
            ("oapi_apikeys/:id", Some(SensitiveResource::OpenApiKey)),
            ("db/changelog_list", Some(SensitiveResource::DdlChanges)),
            ("db/audit_list", None),
            ("triggers-history", None),
            ("memberships", None),
            ("releases?next=/open-apis/spark/v1/apps/app/members", None),
        ] {
            let req = ApiReq::new(
                http::Method::GET,
                format!("/gateway/open-apis/spark/v1/apps/:app_id/{route}"),
            );
            let request = RestRequest::from_api_req(&config, req, &option);
            assert_eq!(request.policy.sensitive, expected, "{route}");
            assert!(request.policy.replay == ReplayPolicy::Standard);
        }
    }

    #[test]
    fn download_resp_data_stays_vec_u8() {
        let resp = DownloadResp {
            api_resp: ApiResp {
                status_code: 200,
                header: http::HeaderMap::new(),
                raw_body: b"download-bytes".to_vec(),
            },
            file_name: Some("resource.bin".to_string()),
            data: b"download-bytes".to_vec(),
        };

        let data: Vec<u8> = resp.data;
        assert_eq!(data, b"download-bytes");
    }

    #[tokio::test]
    async fn page_iterator_reuses_seeded_and_server_tokens() {
        let mut state = PageIteratorState::default()
            .with_page_token(Some("seed-token".to_string()))
            .limit(0);

        let first = state
            .next_page(|page_token| async move {
                assert_eq!(page_token.as_deref(), Some("seed-token"));
                Ok(PageIteratorPage::new(
                    Some(vec![1, 2]),
                    Some("next-token".to_string()),
                    Some(true),
                ))
            })
            .await
            .unwrap();
        assert_eq!(first, Some(1));

        let buffered = state
            .next_page(|_| async { Ok(PageIteratorPage::new(None, None, None)) })
            .await
            .unwrap();
        assert_eq!(buffered, Some(2));

        let second = state
            .next_page(|page_token| async move {
                assert_eq!(page_token.as_deref(), Some("next-token"));
                Ok(PageIteratorPage::new(Some(vec![3]), None, Some(false)))
            })
            .await
            .unwrap();
        assert_eq!(second, Some(3));
        assert_eq!(state.next_page_token(), None);
    }

    #[tokio::test]
    async fn page_iterator_empty_page_exhausts_without_another_fetch() {
        let mut state = PageIteratorState::<i32>::default();

        let item = state
            .next_page(|page_token| async move {
                assert_eq!(page_token, None);
                Ok(PageIteratorPage::new(
                    Some(vec![]),
                    Some("next-token".to_string()),
                    Some(true),
                ))
            })
            .await
            .unwrap();
        assert_eq!(item, None);

        let item = state
            .next_page(|_| async { panic!("an exhausted iterator must not fetch another page") })
            .await
            .unwrap();
        assert_eq!(item, None);
    }

    #[tokio::test]
    async fn page_iterator_rejects_a_stalled_seed_only_if_more_pages_are_expected() {
        for has_more in [true, false] {
            let mut state = PageIteratorState::default().with_page_token(Some("seed".into()));
            let item = state
                .next_page(|cursor| async move {
                    assert_eq!(cursor.as_deref(), Some("seed"));
                    Ok(PageIteratorPage::new(Some(vec![1]), cursor, Some(has_more)))
                })
                .await;
            if has_more {
                assert!(matches!(item, Err(LarkError::RepeatedPageToken)));
            } else {
                assert_eq!(item.unwrap(), Some(1));
            }
            assert_eq!(
                state
                    .next_page(|_| async { panic!("unexpected fetch") })
                    .await
                    .unwrap(),
                None
            );
        }
    }

    #[tokio::test]
    async fn page_iterator_retries_failed_seeded_request() {
        let mut state =
            PageIteratorState::<i32>::default().with_page_token(Some("seed-token".to_string()));

        let error = state
            .next_page(|page_token| async move {
                assert_eq!(page_token.as_deref(), Some("seed-token"));
                Err(LarkError::invalid("request", "request failed"))
            })
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::IllegalParam(message) if message.field == "request"));

        let item = state
            .next_page(|page_token| async move {
                assert_eq!(page_token.as_deref(), Some("seed-token"));
                Ok(PageIteratorPage::new(Some(vec![1]), None, Some(false)))
            })
            .await
            .unwrap();
        assert_eq!(item, Some(1));
    }
}
