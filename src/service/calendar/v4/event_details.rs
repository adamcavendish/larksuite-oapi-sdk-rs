use serde::{Deserialize, Serialize};

use super::CalendarEventResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id, validate_user_json};

/// A file attached to a calendar event.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EventAttachment {
    /// Drive file token.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_token: Option<String>,
    /// Size as a decimal string, preserving the platform's precision.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_size: Option<String>,
    /// Whether the attachment has been deleted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_deleted: Option<bool>,
    /// Attachment display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A custom UI item associated with an event.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EventSchema {
    /// Name of the UI item.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui_name: Option<String>,
    /// Platform-defined display state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui_status: Option<String>,
    /// Target link for the action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_link: Option<String>,
}

/// Event check-in configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EventCheckIn {
    /// Whether check-in is enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_check_in: Option<bool>,
    /// Opening time relative to the event.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_in_start_time: Option<CheckInTime>,
    /// Closing time relative to the event.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check_in_end_time: Option<CheckInTime>,
    /// Whether to notify participants when check-in opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need_notify_attendees: Option<bool>,
}

/// An offset relative to the event start or end.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CheckInTime {
    /// Anchor and direction, for example `before_event_start`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_type: Option<String>,
    /// Offset in minutes. Zero means at the anchor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<i32>,
}

/// Meeting history and document tokens for one event instance.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct InstanceRelationInfo {
    /// Event instance ID returned by the platform.
    pub instance_id: Option<String>,
    /// All historical video meeting IDs, in response order.
    pub meeting_instance_ids: Option<Vec<String>>,
    /// Meeting detail links in response order, when available.
    pub meeting_urls: Option<Vec<String>>,
    /// Document tokens of meeting notes.
    pub meeting_notes: Option<Vec<String>>,
    /// AI notes returned by the platform, if present.
    pub ai_meeting_notes: Option<Vec<String>>,
}

/// A failed lookup inside an otherwise successful response.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FailedInstance {
    /// Instance whose relations could not be read.
    pub instance_id: Option<String>,
    /// Original failure message, for example `No Permission`.
    pub fail_msg: Option<String>,
}

/// Relations and failures are independent. A missing result is inconclusive.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct InstanceRelationData {
    /// Successful lookups in server order.
    pub instance_relation_infos: Option<Vec<InstanceRelationInfo>>,
    /// Per-instance failures, even when the envelope reports success.
    pub failed_instance_ids: Option<Vec<FailedInstance>>,
}

impl_resp!(GetInstanceRelationResp, InstanceRelationData);

impl CalendarEventResource<'_> {
    /// Read one event instance's meeting history and regular meeting notes.
    ///
    /// Requires a user token with `calendar:calendar.event:read`. This read
    /// uses the configured retries and does not request AI notes. Inspect
    /// [InstanceRelationData::failed_instance_ids] even on success.
    pub async fn get_instance_relation(
        &self,
        calendar_id: &str,
        instance_id: &str,
        option: &RequestOption,
    ) -> Result<GetInstanceRelationResp, LarkError> {
        validate_user_json(self.config, option)?;
        validate_path_id("calendar_id", calendar_id)?;
        validate_path_id("instance_id", instance_id)?;
        #[derive(Serialize)]
        struct RelationRequest<'a> {
            instance_ids: [&'a str; 1],
            need_meeting_instance_ids: bool,
            need_meeting_notes: bool,
            need_ai_meeting_notes: bool,
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/mget_instance_relation_info",
            vec![AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", calendar_id)
        .json_body(&RelationRequest {
            instance_ids: [instance_id],
            need_meeting_instance_ids: true,
            need_meeting_notes: true,
            need_ai_meeting_notes: false,
        })?
        .send_response::<InstanceRelationData, GetInstanceRelationResp>()
        .await
    }
}
