use super::LarkClient;
use crate::constants::AccessTokenType;
use crate::error::{LarkError, TransportError};
use crate::req::{ApiReq, RequestOption};
use crate::resp::{ApiResp, RawResponse};
use crate::transport::{self, RequestPolicy};

impl LarkClient {
    /// Execute a custom OpenAPI request with SDK auth and token handling.
    ///
    /// This is the raw escape hatch for endpoints that do not have a generated
    /// service wrapper yet. Prefer generated service methods when available.
    /// Set [`ApiReq::supported_access_token_types`] to the token accepted by
    /// the endpoint, or use [`LarkClient::raw_request_with_token`] for the common
    /// single-token case.
    pub async fn raw_request(
        &self,
        api_req: &ApiReq,
        option: &RequestOption,
    ) -> Result<ApiResp, LarkError> {
        transport::request(
            &self.config,
            api_req,
            option,
            RequestPolicy::for_request(&self.config, api_req),
        )
        .await
    }

    /// Execute a custom OpenAPI request with the given supported token type.
    pub async fn raw_request_with_token(
        &self,
        mut api_req: ApiReq,
        token_type: AccessTokenType,
        option: &RequestOption,
    ) -> Result<ApiResp, LarkError> {
        api_req.supported_access_token_types = vec![token_type];
        self.raw_request(&api_req, option).await
    }

    /// Execute a custom OpenAPI request and deserialize its `data` field.
    ///
    /// Set [`ApiReq::supported_access_token_types`] to the token accepted by
    /// the endpoint, or use [`LarkClient::raw_request_typed_with_token`] for the
    /// common single-token case.
    ///
    /// With the standard retry and redirect policy, [`RequestOption::file_download`]
    /// skips decoding. Check [`ApiResp::check_status`] before reading the bytes
    /// from [`ApiResp::raw_body`]. The synthetic zero code does not confirm success.
    pub async fn raw_request_typed<T: for<'de> serde::Deserialize<'de>>(
        &self,
        api_req: &ApiReq,
        option: &RequestOption,
    ) -> Result<(ApiResp, RawResponse<T>), LarkError> {
        transport::request_typed(
            &self.config,
            api_req,
            option,
            RequestPolicy::for_request(&self.config, api_req),
            transport::EnvelopeMode::Required,
        )
        .await
    }

    /// Execute a custom OpenAPI request with the given supported token type and
    /// deserialize its `data` field.
    pub async fn raw_request_typed_with_token<T: for<'de> serde::Deserialize<'de>>(
        &self,
        mut api_req: ApiReq,
        token_type: AccessTokenType,
        option: &RequestOption,
    ) -> Result<(ApiResp, RawResponse<T>), LarkError> {
        api_req.supported_access_token_types = vec![token_type];
        self.raw_request_typed(&api_req, option).await
    }

    pub async fn download_file(&self, url: &str) -> Result<Vec<u8>, LarkError> {
        let started = tokio::time::Instant::now();
        let resp = self
            .config
            .http_client
            .request(http::Method::GET, url)?
            .send()
            .await?;

        let status = resp.status();
        if !status.is_success() {
            return Err(TransportError::status(status.as_u16(), resp.headers()).into());
        }
        let remaining = self.config.req_timeout.saturating_sub(started.elapsed());
        Ok(transport::buffer_response(resp, remaining, None)
            .await?
            .raw_body)
    }
}
