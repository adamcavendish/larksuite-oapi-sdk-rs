use tokio::time::{Instant, timeout_at};

use super::{
    AccountsGrant, AccountsPost, AccountsTokenResponse, DevicePoll, decode_grant, grant_rejection,
};
use crate::constants::{ERR_CODE_DEVICE_AUTHORIZATION_PENDING, OAUTH_TOKEN_URL_PATH};
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::authen::v1::{
    AccessToken, AccessTokenResp, AccessTokenRespData, DeviceAuthorization, OAuthGrant,
    OAuthTokenRequestBody,
};

const BEARER_OPERATION: &str = "Bearer token request";

/// A user token issued or refreshed through the Accounts Bearer flow.
#[non_exhaustive]
pub struct BearerTokenResp {
    /// Issued credentials. Keep the previous refresh token if none is returned.
    pub data: AccessTokenRespData,
    /// Advisory about the grant, such as a change in approved scopes.
    pub status_message: Option<String>,
}

redacted_debug!(BearerTokenResp);

impl AccessToken<'_> {
    /// Start device authorization at the configured Accounts base with an app
    /// secret. Present the verification link, then call [Self::poll_device_token_bearer].
    pub async fn request_device_authorization_bearer(
        &self,
        scope: Option<&str>,
    ) -> Result<DeviceAuthorization, LarkError> {
        self.request_accounts_device(scope).await
    }

    /// Poll Accounts v3 for a Bearer user token without a DPoP key. Wait the
    /// supplied interval (default five seconds) before each request. Only
    /// pending and slow-down responses allow another poll.
    pub async fn poll_device_token_bearer(
        &self,
        device: &DeviceAuthorization,
    ) -> Result<BearerTokenResp, LarkError> {
        let mut poll = DevicePoll::new(device)?;
        let grant = self.device_grant(device)?;
        let endpoint = self.accounts_url(OAUTH_TOKEN_URL_PATH)?;
        loop {
            let remaining = poll.wait().await?;
            let response = self
                .accounts_post(
                    &endpoint,
                    AccountsPost::Grant(grant, None),
                    self.config.req_timeout.min(remaining),
                )
                .await?;
            if let Some(token) = poll.accept(&response)? {
                return Ok(token);
            }
        }
    }

    /// Refresh a Bearer user token once at Accounts v3. Serialize refreshes
    /// for each credential. A lost response may conceal a successful rotation.
    pub async fn refresh_bearer(&self, refresh_token: &str) -> Result<BearerTokenResp, LarkError> {
        let body = self.refresh_grant(refresh_token)?;
        let endpoint = self.accounts_url(OAUTH_TOKEN_URL_PATH)?;
        let response = self
            .accounts_post(
                &endpoint,
                AccountsPost::Grant(AccountsGrant::Refresh(&body), None),
                self.config.req_timeout,
            )
            .await?;
        BearerTokenResp::decode(&response)
    }

    /// Poll the Open API v2 endpoint until approval, denial or expiry.
    /// An omitted or zero polling interval defaults to five seconds.
    pub async fn poll_device_token(
        &self,
        device: &DeviceAuthorization,
        option: &RequestOption,
    ) -> Result<AccessTokenResp, LarkError> {
        let mut poll = DevicePoll::new(device)?;
        self.require_app_secret()?;
        loop {
            poll.wait().await?;
            let body = OAuthTokenRequestBody {
                grant_type: "urn:ietf:params:oauth:grant-type:device_code".to_owned(),
                device_code: Some(device.device_code.clone()),
                ..Default::default()
            };
            let request = self.send_oauth_request(body, OAuthGrant::Device, option);
            let response = timeout_at(poll.deadline, request)
                .await
                .map_err(|_| LarkError::ClientTimeout("device authorization expired".into()))??;
            if let Some(token) = poll.accept(&response)? {
                return Ok(token.into_v2(response));
            }
        }
    }

    /// Refresh a user access token once at the Open API v2 endpoint.
    pub async fn refresh(
        &self,
        refresh_token: &str,
        scope: Option<&str>,
        option: &RequestOption,
    ) -> Result<AccessTokenResp, LarkError> {
        let body = OAuthTokenRequestBody {
            grant_type: "refresh_token".to_string(),
            refresh_token: Some(refresh_token.to_string()),
            scope: scope.map(|s| s.to_string()),
            ..Default::default()
        };
        let response = self
            .send_oauth_request(body, OAuthGrant::Refresh, option)
            .await?;
        Ok(BearerTokenResp::decode(&response)?.into_v2(response))
    }
}

impl DevicePoll {
    fn accept(&mut self, response: &ApiResp) -> Result<Option<BearerTokenResp>, LarkError> {
        if Instant::now() >= self.deadline {
            return Err(LarkError::ClientTimeout(
                "device authorization expired".into(),
            ));
        }
        let token: AccountsTokenResponse = decode_grant(response, BEARER_OPERATION)?;
        if matches!(response.status_code, 200 | 400)
            && matches!(token.code, 0 | ERR_CODE_DEVICE_AUTHORIZATION_PENDING)
            && token.has_no_tokens()
        {
            match token.error.as_str() {
                "slow_down" => {
                    self.slow_down();
                    return Ok(None);
                }
                "authorization_pending" => return Ok(None),
                "" if token.code == ERR_CODE_DEVICE_AUTHORIZATION_PENDING => return Ok(None),
                _ => {}
            }
        }
        BearerTokenResp::issued(response, token).map(Some)
    }
}

impl BearerTokenResp {
    fn decode(response: &ApiResp) -> Result<Self, LarkError> {
        Self::issued(response, decode_grant(response, BEARER_OPERATION)?)
    }

    fn issued(response: &ApiResp, token: AccountsTokenResponse) -> Result<Self, LarkError> {
        if response.status_code != 200 || token.code != 0 || !token.error.is_empty() {
            return Err(grant_rejection(response, BEARER_OPERATION));
        }
        let mut data = token.data;
        if data
            .token_type
            .as_deref()
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("DPoP"))
        {
            return Err(LarkError::DPoPBinding(
                "Bearer request returned a DPoP token without a proof key".into(),
            ));
        }
        if data
            .access_token
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
        {
            return Err(grant_rejection(response, BEARER_OPERATION));
        }
        data.refresh_token = data.refresh_token.filter(|value| !value.trim().is_empty());
        data.token_type = data.token_type.filter(|value| !value.is_empty());
        data.scope = data.scope.filter(|value| !value.is_empty());
        data.expires_in = data.expires_in.filter(|value| *value > 0);
        data.refresh_token_expires_in = data.refresh_token_expires_in.filter(|value| *value > 0);
        Ok(Self {
            data,
            status_message: token.status_message,
        })
    }

    fn into_v2(self, api_resp: ApiResp) -> AccessTokenResp {
        AccessTokenResp {
            api_resp,
            data: Some(self.data),
        }
    }
}
