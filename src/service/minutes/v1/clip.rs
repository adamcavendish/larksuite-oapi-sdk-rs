//! Create an asynchronous clip from a completed recording.

use serde::{Deserialize, Serialize};

use super::{MinutesResource, minute_token_from_url, validate_minute_token};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_json};

/// One interval relative to the beginning of the recording, in milliseconds.
#[derive(Clone, Serialize)]
pub struct ClipRange {
    start_time: String,
    end_time: String,
}
redacted_debug!(ClipRange);

impl ClipRange {
    /// The duration must exceed 1,000 ms, including for overlapping ranges.
    pub fn new(start_ms: u64, end_ms: u64) -> Result<Self, LarkError> {
        if end_ms.saturating_sub(start_ms) <= 1_000 {
            return Err(LarkError::out_of_range(
                "ranges",
                "each clip range must exceed 1000 ms",
            ));
        }
        Ok(Self {
            start_time: start_ms.to_string(),
            end_time: end_ms.to_string(),
        })
    }
}

/// The submitted clip. Media and transcript generation continue asynchronously.
#[derive(Clone, Deserialize)]
#[non_exhaustive]
pub struct ClipMinuteRespData {
    /// Complete link to the new clip, including any query string or fragment.
    pub minute_url: Option<String>,
}
redacted_debug!(ClipMinuteRespData);
impl_resp!(ClipMinuteResp, ClipMinuteRespData, redacted);

impl ClipMinuteRespData {
    /// Extract the new minute token when the service returns a recognized link.
    pub fn minute_token(&self) -> Option<String> {
        minute_token_from_url(self.minute_url.as_deref()?)
    }
}

#[derive(Serialize)]
struct ClipBody<'a> {
    time_ranges: &'a [ClipRange],
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<&'a str>,
}

impl MinutesResource<'_> {
    /// Submit one clip with a user token. The server merges overlapping or
    /// adjacent ranges and supplies a default title when omitted. This call
    /// sends once without following redirects or polling for completion.
    pub async fn clip(
        &self,
        minute_token: &str,
        time_ranges: &[ClipRange],
        title: Option<&str>,
        option: &RequestOption,
    ) -> Result<ClipMinuteResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_minute_token(minute_token)?;
        if time_ranges.is_empty() {
            return Err(LarkError::missing(
                "ranges",
                "at least one clip range is required",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/minutes/v1/minutes/:minute_token/clip",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("minute_token", minute_token)
        .json_body(&ClipBody { time_ranges, title })?
        .without_replay()
        .send_response()
        .await
    }
}
