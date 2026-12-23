//! User-scoped event subscriptions shared by Minutes and VC.

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{EmptyResp, RestRequest, validate_user_json};

pub(super) async fn change_subscription(
    config: &Config,
    path: &'static str,
    event_type: &'static str,
    option: &RequestOption,
) -> Result<EmptyResp, LarkError> {
    validate_user_json(config, option)?;
    RestRequest::new(
        config,
        http::Method::POST,
        path,
        vec![AccessTokenType::User],
        option,
    )
    .json_body(&serde_json::json!({"event_type": event_type}))?
    .without_replay()
    .send_empty()
    .await
}
