use super::V1;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_tenant_json};

/// Response data for get connection.
#[derive(Clone, Default, serde::Deserialize)]
#[non_exhaustive]
pub struct GetConnectionRespData {
    /// Number of active connections, including zero.
    #[serde(default)]
    pub online_instance_cnt: Option<i64>,
}
redacted_debug!(GetConnectionRespData);
impl_resp!(GetConnectionResp, GetConnectionRespData, redacted);

/// Operations for connection.
pub struct ConnectionResource<'a> {
    config: &'a crate::config::Config,
}
impl<'a> V1<'a> {
    /// Access connection operations.
    pub fn connection(&self) -> ConnectionResource<'a> {
        ConnectionResource {
            config: self.outbound_ip.config,
        }
    }
}

impl ConnectionResource<'_> {
    /// GET `/open-apis/event/v1/connection`. Requires a tenant token.
    /// Retries use the original URL. Redirects are disabled.
    pub async fn get(&self, option: &RequestOption) -> Result<GetConnectionResp, LarkError> {
        validate_tenant_json(self.config, option)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/event/v1/connection",
            vec![AccessTokenType::Tenant],
            option,
        )
        .retry_same_request()
        .send_response::<GetConnectionRespData, GetConnectionResp>()
        .await
    }
}
