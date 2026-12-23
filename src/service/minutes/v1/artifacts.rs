use serde::Deserialize;

use super::{MinutesResource, validate_minute_token};
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_or_tenant_json};

/// A chapter with offsets in milliseconds, preserved as decimal strings.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MinuteChapter {
    /// Chapter heading.
    pub title: Option<String>,
    /// Start offset in the recording.
    pub start_ms: Option<String>,
    /// End offset in the recording.
    pub stop_ms: Option<String>,
    /// Chapter summary, which may contain rich text.
    pub summary_content: Option<String>,
}

/// A to-do returned by [MinutesResource::artifacts].
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MinuteTodo {
    /// Text of the action item.
    pub content: Option<String>,
    /// Assignees in server order.
    pub assignees: Option<Vec<String>>,
    /// Missing means the completion state is unknown.
    pub is_done: Option<bool>,
    /// Opaque ID for [MinutesResource::edit_todos].
    pub todo_id: Option<String>,
    /// Operation reported by the platform.
    pub operation: Option<String>,
}

/// AI artifacts from one recording. Missing lists are distinct from empty lists.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct MinuteArtifactsData {
    /// Current full summary, including its original formatting.
    pub summary: Option<String>,
    /// Chapters in server order.
    pub minute_chapters: Option<Vec<MinuteChapter>>,
    /// Action items and their IDs.
    pub minute_todos: Option<Vec<MinuteTodo>>,
    /// Suggested keywords.
    pub keywords: Option<Vec<String>>,
    /// Transcript text returned with the artifacts.
    pub transcript: Option<String>,
}

impl_resp!(GetMinuteArtifactsResp, MinuteArtifactsData);

impl MinutesResource<'_> {
    /// Read AI artifacts with a user or tenant token and `minutes:minutes.artifacts:read`.
    ///
    /// Pass the bare minute token. This GET uses the configured read retry policy.
    /// If generation is still in progress (platform code `2091003`), the caller
    /// decides when to try again. The SDK does not poll or request access.
    pub async fn artifacts(
        &self,
        minute_token: &str,
        option: &RequestOption,
    ) -> Result<GetMinuteArtifactsResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_minute_token(minute_token)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/minutes/v1/minutes/:minute_token/artifacts",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("minute_token", minute_token)
        .send_response::<MinuteArtifactsData, GetMinuteArtifactsResp>()
        .await
    }
}
