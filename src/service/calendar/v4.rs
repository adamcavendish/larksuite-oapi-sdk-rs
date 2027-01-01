use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{
    EmptyResp, PageQuery, RestRequest, validate_path_id, validate_tenant_json,
    validate_user_or_tenant_json,
};

mod attendee;
mod event_details;
mod event_search;
mod event_write;
mod freebusy;
mod occurrences;
pub use attendee::*;
pub use event_details::*;
pub use event_search::*;
pub use event_write::*;
pub use freebusy::*;
pub use occurrences::*;

// ── Domain types ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Calendar {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "type")]
    pub type_: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary_alias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_deleted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_third_party: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimeInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EventLocation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EventAttendee {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attendee_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rsvp_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_optional: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_organizer: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_external: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_members: Option<Vec<AttendeeChatMember>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub third_party_email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "type")]
    pub type_: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operate_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource_customization: Option<Vec<AttendeeResourceCustomization>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_reason: Option<String>,
    /// Webinar role for a user or chat, such as `speaker` or `audience`.
    /// Omitted on serialization so reusing an attendee cannot assign a role.
    #[serde(skip_serializing)]
    pub webinar_role: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AttendeeChatMember {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rsvp_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_optional: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_organizer: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_external: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AttendeeResourceCustomization {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Vec<AttendeeResourceCustomizationOption>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AttendeeResourceCustomizationOption {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub others_content: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CalendarEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organizer_calendar_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub need_notification: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<TimeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<TimeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vchat: Option<Vchat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attendee_ability: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_busy_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<EventLocation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminders: Option<Vec<Reminder>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurrence: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_exception: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurring_event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_organizer: Option<EventOrganizer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attendees: Option<Vec<EventAttendee>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more_attendee: Option<bool>,
    /// Rich text supplied alongside the plain description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_rich: Option<String>,
    /// Current calendar's RSVP status.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_rsvp_status: Option<String>,
    /// Attached files, including entries marked as deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<EventAttachment>>,
    /// Check-in window and notification settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_check_in: Option<EventCheckIn>,
    /// Creation timestamp in Unix seconds, as a decimal string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub create_time: Option<String>,
    /// Custom UI items on the event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schemas: Option<Vec<EventSchema>>,
    /// Event origin as reported by the platform.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Whether the event is external, independently of individual attendees.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_external: Option<bool>,
    /// Whether the event is a webinar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_webinar: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Vchat {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vc_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub live_link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_settings: Option<MeetingSettings>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MeetingSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join_meeting_permission: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_screen_sharing: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_attendee_unmute: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_record: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub participant_count: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remind_before_event_min: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_waiting_room: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_record: Option<bool>,
    /// Designated meeting hosts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assign_hosts: Option<Vec<String>>,
    /// Whether the meeting lobby is enabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_lobby: Option<bool>,
    /// Whether attendees can start the meeting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_attendees_start: Option<bool>,
}

redacted_debug!(MeetingSettings);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Reminder {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<i32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EventOrganizer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CalendarAcl {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acl_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<AclScope>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AclScope {
    #[serde(default, skip_serializing_if = "Option::is_none", rename = "type")]
    pub type_: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimeZone {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_abbr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_dst: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dst_offset: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utc_offset: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ExchangeBinding {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange_binding_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exchange_account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CalendarSetting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pre_pull_minutes: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_add_bot: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FreeBusyEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimeoffEvent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeoff_event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Instance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<TimeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<TimeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_exception: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_link: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub organizer_calendar_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vchat: Option<Vchat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attendee_ability: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_busy_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<EventLocation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recurring_event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event_organizer: Option<EventOrganizer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attendees: Option<Vec<EventAttendee>>,
    /// RSVP status of the current calendar for this occurrence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_rsvp_status: Option<String>,
    /// Markdown description, kept separately from the plain description.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_rich: Option<String>,
    /// Whether this occurrence is a webinar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_webinar: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UserCalendar {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<Calendar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Freebusy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rsvp_status: Option<String>,
    /// Whether the interval represents time off. Missing when the source
    /// is unknown or the caller cannot see this information.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_timeoff: Option<bool>,
    /// Title of the event that occupies this interval, when visible.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// ID of the event that occupies this interval, when visible.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UserFreebusy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freebusy_items: Option<Vec<Freebusy>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct EventSearchFilter {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<TimeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<TimeInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_ids: Option<Vec<String>>,
}

// ── Request body types ──

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateCalendarReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_alias: Option<String>,
}

/// Request body for joining an event through an opaque calendar share token.
#[derive(Debug, Clone, Serialize)]
#[non_exhaustive]
pub struct JoinCalendarEventReqBody {
    pub share_token: String,
}

impl JoinCalendarEventReqBody {
    pub fn new(share_token: impl Into<String>) -> Self {
        Self {
            share_token: share_token.into(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PatchCalendarReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub permissions: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary_alias: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateEventReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need_notification: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<TimeInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<TimeInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vchat: Option<Vchat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendee_ability: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_busy_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<EventLocation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reminders: Option<Vec<Reminder>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recurrence: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendees: Option<Vec<EventAttendee>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PatchEventReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need_notification: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<TimeInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<TimeInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vchat: Option<Vchat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendee_ability: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_busy_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<EventLocation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reminders: Option<Vec<Reminder>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recurrence: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendees: Option<Vec<EventAttendee>>,
}

/// Request body for transferring an event's organizer.
///
/// This operation is irreversible. For recurring events, the transfer applies
/// to the entire series, including its exceptions.
#[derive(Debug, Clone, Serialize)]
pub struct TransferEventReqBody {
    /// The `open_id` of the user or bot that becomes the new organizer.
    pub to_user_id: String,
    /// Whether to remove the original organizer rather than retaining them as
    /// an attendee. This field is serialized even when `false`.
    pub need_remove_original_organizer: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateAttendeeReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendees: Option<Vec<EventAttendee>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need_notification: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_start_time_admin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_enable_admin: Option<bool>,
    /// Legacy wire field. To control room contact invitations, use
    /// [CreateAttendeeQuery::add_operator_to_attendee].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub add_operator_edit_call_permission: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DeleteAttendeeReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendee_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need_notification: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance_start_time_admin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_enable_admin: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateAclReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<AclScope>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateExchangeBindingReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin_account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exchange_account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PatchCalendarSettingReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_pull_minutes: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_add_bot: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ListFreeBusyReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_min: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_max: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id_list: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_id_list: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MgetCalendarReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calendar_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SearchCalendarReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PrimarysCalendarReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ReplyEventReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rsvp_status: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SearchEventReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter: Option<EventSearchFilter>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct BatchFreeBusyReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_min: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_max: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_external_calendar: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_busy: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need_rsvp_status: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct GenerateCaldavConfReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateTimeoffEventReqBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

// ── Response wrappers ──

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CalendarListData {
    #[serde(default)]
    pub calendar_list: Vec<Calendar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CalendarEventData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub event: Option<CalendarEvent>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CalendarEventListData {
    #[serde(default)]
    pub items: Vec<CalendarEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_token: Option<String>,
}

/// A user Calendar did not add to an event.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FilteredUser {
    /// ID in the `user_id_type` used for the invitation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    /// Reason reported by Calendar, such as `collaboration_permission`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filter_type: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AttendeeListData {
    /// The list endpoint returns `items`. Invitations return `attendees`.
    #[serde(default, alias = "attendees")]
    pub items: Vec<EventAttendee>,
    /// Users who did not join, even when the invitation request succeeded.
    /// Absent on attendee lists and when Calendar omits the result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filtered_users: Option<Vec<FilteredUser>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AclListData {
    #[serde(default)]
    pub acls: Vec<CalendarAcl>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimeZoneListData {
    #[serde(default)]
    pub timezone_list: Vec<TimeZone>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FreeBusyData {
    #[serde(default)]
    pub free_busy: std::collections::HashMap<String, Vec<FreeBusyEvent>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MgetCalendarData {
    #[serde(default)]
    pub calendars: Vec<Calendar>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SearchCalendarData {
    #[serde(default)]
    pub items: Vec<Calendar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SubscribeCalendarData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calendar: Option<Calendar>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PrimarysCalendarData {
    #[serde(default)]
    pub calendars: Vec<UserCalendar>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InstanceViewData {
    #[serde(default)]
    pub items: Vec<Instance>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct InstancesData {
    #[serde(default)]
    pub items: Vec<Instance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SearchEventData {
    #[serde(default)]
    pub items: Vec<CalendarEvent>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ChatMemberListData {
    #[serde(default)]
    pub items: Vec<AttendeeChatMember>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_more: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MeetingChatData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_chat_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applink: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MeetingMinuteData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doc_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct BatchFreeBusyData {
    #[serde(default)]
    pub freebusy_lists: Vec<UserFreebusy>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CaldavConfData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
}

redacted_debug!(CaldavConfData);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TimeoffEventData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeoff_event_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl_resp!(CreateCalendarResp, Calendar);
impl_resp!(GetCalendarResp, Calendar);
impl_resp!(PatchCalendarResp, Calendar);
impl_resp!(ListCalendarResp, CalendarListData);
impl_resp!(CreateEventResp, CalendarEventData);
impl_resp!(GetEventResp, CalendarEventData);
impl_resp!(PatchEventResp, CalendarEventData);
impl_resp!(ListEventResp, CalendarEventListData);
impl_resp!(CreateAttendeeResp, AttendeeListData);
impl_resp!(ListAttendeeResp, AttendeeListData);
impl_resp!(CreateAclResp, CalendarAcl);
impl_resp!(ListAclResp, AclListData);
impl_resp!(ListTimeZoneResp, TimeZoneListData);
impl_resp!(CreateExchangeBindingResp, ExchangeBinding);
impl_resp!(GetExchangeBindingResp, ExchangeBinding);
impl_resp!(GetCalendarSettingResp, CalendarSetting);
impl_resp!(PatchCalendarSettingResp, CalendarSetting);
impl_resp!(ListFreeBusyResp, FreeBusyData);
impl_resp!(MgetCalendarResp, MgetCalendarData);
impl_resp!(SearchCalendarResp, SearchCalendarData);
impl_resp!(SubscribeCalendarResp, SubscribeCalendarData);
impl_resp!(PrimarysCalendarResp, PrimarysCalendarData);
impl_resp!(InstanceViewResp, InstanceViewData);
impl_resp!(InstancesResp, InstancesData);
impl_resp!(ReplyEventResp, ());
impl_resp!(SearchEventResp, SearchEventData);
impl_resp!(ListChatMemberResp, ChatMemberListData);
impl_resp!(CreateMeetingChatResp, MeetingChatData);
impl_resp!(CreateMeetingMinuteResp, MeetingMinuteData);
impl_resp!(BatchFreeBusyResp, BatchFreeBusyData);
impl_resp!(GenerateCaldavConfResp, CaldavConfData);
impl_resp!(CreateTimeoffEventResp, TimeoffEventData);

// ── Resources ──

pub struct CalendarResource<'a> {
    config: &'a Config,
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct GetCalendarQuery<'a> {
    pub calendar_id: &'a str,
}

impl<'a> GetCalendarQuery<'a> {
    pub fn new(calendar_id: &'a str) -> Self {
        Self { calendar_id }
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct ListCalendarQuery<'a> {
    pub page: PageQuery<'a>,
    pub sync_token: Option<&'a str>,
}

impl<'a> ListCalendarQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn sync_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.sync_token = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SearchCalendarQuery<'a> {
    pub body: &'a SearchCalendarReqBody,
    pub page: PageQuery<'a>,
}

impl<'a> SearchCalendarQuery<'a> {
    pub fn new(body: &'a SearchCalendarReqBody) -> Self {
        Self {
            body,
            page: PageQuery::new(),
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }
}

impl<'a> CalendarResource<'a> {
    /// Joins an event using the opaque token from its share link, QR code, or
    /// RSVP card. This endpoint deliberately does not accept an event ID.
    pub async fn join_event(
        &self,
        body: &JoinCalendarEventReqBody,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/join_event",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .json_body(body)?
        .send_empty()
        .await
    }

    pub async fn create(
        &self,
        body: &CreateCalendarReqBody,
        option: &RequestOption,
    ) -> Result<CreateCalendarResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_response::<Calendar, CreateCalendarResp>()
        .await
    }

    pub async fn get(
        &self,
        calendar_id: &str,
        option: &RequestOption,
    ) -> Result<GetCalendarResp, LarkError> {
        let query = GetCalendarQuery::new(calendar_id);
        self.get_by_query(&query, option).await
    }

    pub async fn get_by_query(
        &self,
        query: &GetCalendarQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetCalendarResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{}", query.calendar_id);
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_response::<Calendar, GetCalendarResp>()
        .await
    }

    pub async fn patch(
        &self,
        calendar_id: &str,
        body: &PatchCalendarReqBody,
        option: &RequestOption,
    ) -> Result<PatchCalendarResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}");
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_response::<Calendar, PatchCalendarResp>()
        .await
    }

    pub async fn delete(
        &self,
        calendar_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn list(
        &self,
        page_size: Option<i32>,
        page_token: Option<&str>,
        sync_token: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListCalendarResp, LarkError> {
        let query = ListCalendarQuery {
            page: PageQuery::from_parts(page_size, page_token),
            sync_token,
        };
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListCalendarQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListCalendarResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/calendar/v4/calendars",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .query("sync_token", query.sync_token)
        .send_response::<CalendarListData, ListCalendarResp>()
        .await
    }

    pub async fn primary(
        &self,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetCalendarResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/primary",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .send_response::<Calendar, GetCalendarResp>()
        .await
    }

    pub async fn mget(
        &self,
        body: &MgetCalendarReqBody,
        option: &RequestOption,
    ) -> Result<MgetCalendarResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/mget",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_response::<MgetCalendarData, MgetCalendarResp>()
        .await
    }

    pub async fn primarys(
        &self,
        body: &PrimarysCalendarReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<PrimarysCalendarResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/primarys",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .json_body(body)?
        .send_response::<PrimarysCalendarData, PrimarysCalendarResp>()
        .await
    }

    pub async fn search(
        &self,
        body: &SearchCalendarReqBody,
        page_token: Option<&str>,
        page_size: Option<i32>,
        option: &RequestOption,
    ) -> Result<SearchCalendarResp, LarkError> {
        let query = SearchCalendarQuery {
            body,
            page: PageQuery::from_parts(page_size, page_token),
        };
        self.search_by_query(&query, option).await
    }

    pub async fn search_by_query(
        &self,
        query: &SearchCalendarQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchCalendarResp, LarkError> {
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/search",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .json_body(query.body)?;
        request
            .send_response::<SearchCalendarData, SearchCalendarResp>()
            .await
    }

    pub async fn subscribe(
        &self,
        calendar_id: &str,
        option: &RequestOption,
    ) -> Result<SubscribeCalendarResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}/subscribe");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .send_response::<SubscribeCalendarData, SubscribeCalendarResp>()
        .await
    }

    pub async fn subscription(&self, option: &RequestOption) -> Result<EmptyResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/subscription",
            vec![AccessTokenType::User],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn unsubscribe(
        &self,
        calendar_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}/unsubscribe");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn unsubscription(&self, option: &RequestOption) -> Result<EmptyResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/unsubscription",
            vec![AccessTokenType::User],
            option,
        )
        .send_empty()
        .await
    }
}

pub struct CalendarEventResource<'a> {
    config: &'a Config,
}

/// Create an event with an optional app- and calendar-scoped key.
#[derive(Clone, Copy)]
#[must_use]
pub struct CreateEventQuery<'a> {
    calendar_id: &'a str,
    body: &'a CreateEventReqBody,
    user_id_type: Option<&'a str>,
    idempotency_key: Option<&'a str>,
    options: EventWriteOptions<'a>,
}

impl<'a> CreateEventQuery<'a> {
    /// Start with a single-attempt creation request.
    pub fn new(calendar_id: &'a str, body: &'a CreateEventReqBody) -> Self {
        Self {
            calendar_id,
            body,
            user_id_type: None,
            idempotency_key: None,
            options: EventWriteOptions::new(),
        }
    }

    /// Select the user ID type for this request.
    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    /// Set additional event fields in the JSON body.
    pub fn options(mut self, options: EventWriteOptions<'a>) -> Self {
        self.options = options;
        self
    }

    /// Reuse one nonblank key for every attempt to create the same event.
    pub fn idempotency_key(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.idempotency_key = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct GetEventQuery<'a> {
    pub calendar_id: &'a str,
    pub event_id: &'a str,
    pub user_id_type: Option<&'a str>,
    /// Read on behalf of this user with tenant credentials.
    pub op_user_id: Option<&'a str>,
    /// Request VC settings for an editable event. Defaults to false.
    pub need_meeting_settings: Option<bool>,
    /// Include attendees. Defaults to false.
    pub need_attendee: Option<bool>,
    /// Maximum attendees to return. The platform default is 10 and the maximum is 100.
    pub max_attendee_num: Option<i32>,
}

impl<'a> GetEventQuery<'a> {
    pub fn new(calendar_id: &'a str, event_id: &'a str) -> Self {
        Self {
            calendar_id,
            event_id,
            op_user_id: None,
            need_meeting_settings: None,
            need_attendee: None,
            max_attendee_num: None,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    /// Read on behalf of this user with tenant credentials.
    #[must_use]
    pub fn op_user_id(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.op_user_id = value.into();
        self
    }

    /// Request VC settings for an editable event. Defaults to false.
    #[must_use]
    pub fn need_meeting_settings(mut self, value: impl Into<Option<bool>>) -> Self {
        self.need_meeting_settings = value.into();
        self
    }

    /// Include attendees. Defaults to false.
    #[must_use]
    pub fn need_attendee(mut self, value: impl Into<Option<bool>>) -> Self {
        self.need_attendee = value.into();
        self
    }

    /// Maximum attendees to return. The platform default is 10 and the maximum is 100.
    #[must_use]
    pub fn max_attendee_num(mut self, value: impl Into<Option<i32>>) -> Self {
        self.max_attendee_num = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct TransferEventQuery<'a> {
    pub calendar_id: &'a str,
    pub event_id: &'a str,
    pub body: &'a TransferEventReqBody,
    pub user_id_type: Option<&'a str>,
}

impl<'a> TransferEventQuery<'a> {
    pub fn new(calendar_id: &'a str, event_id: &'a str, body: &'a TransferEventReqBody) -> Self {
        Self {
            calendar_id,
            event_id,
            body,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListEventQuery<'a> {
    pub calendar_id: &'a str,
    pub page: PageQuery<'a>,
    pub anchor_time: Option<&'a str>,
    pub sync_token: Option<&'a str>,
    pub start_time: Option<&'a str>,
    pub end_time: Option<&'a str>,
    pub user_id_type: Option<&'a str>,
    /// Read on behalf of this user with tenant credentials.
    pub op_user_id: Option<&'a str>,
}

impl<'a> ListEventQuery<'a> {
    pub fn new(calendar_id: &'a str) -> Self {
        Self {
            calendar_id,
            page: PageQuery::new(),
            anchor_time: None,
            sync_token: None,
            start_time: None,
            end_time: None,
            op_user_id: None,
            user_id_type: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn anchor_time(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.anchor_time = value.into();
        self
    }

    pub fn sync_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.sync_token = value.into();
        self
    }

    pub fn start_time(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.start_time = value.into();
        self
    }

    pub fn end_time(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.end_time = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    /// Read on behalf of this user with tenant credentials.
    #[must_use]
    pub fn op_user_id(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.op_user_id = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct InstanceViewEventQuery<'a> {
    pub calendar_id: &'a str,
    pub start_time: Option<&'a str>,
    pub end_time: Option<&'a str>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> InstanceViewEventQuery<'a> {
    pub fn new(calendar_id: &'a str) -> Self {
        Self {
            calendar_id,
            start_time: None,
            end_time: None,
            user_id_type: None,
        }
    }

    pub fn start_time(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.start_time = value.into();
        self
    }

    pub fn end_time(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.end_time = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct InstancesEventQuery<'a> {
    pub calendar_id: &'a str,
    pub event_id: &'a str,
    pub page: PageQuery<'a>,
    pub start_time: Option<&'a str>,
    pub end_time: Option<&'a str>,
}

impl<'a> InstancesEventQuery<'a> {
    pub fn new(calendar_id: &'a str, event_id: &'a str) -> Self {
        Self {
            calendar_id,
            event_id,
            page: PageQuery::new(),
            start_time: None,
            end_time: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn start_time(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.start_time = value.into();
        self
    }

    pub fn end_time(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.end_time = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct SearchEventQuery<'a> {
    pub calendar_id: &'a str,
    pub body: &'a SearchEventReqBody,
    pub page: PageQuery<'a>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> SearchEventQuery<'a> {
    pub fn new(calendar_id: &'a str, body: &'a SearchEventReqBody) -> Self {
        Self {
            calendar_id,
            body,
            page: PageQuery::new(),
            user_id_type: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

fn validate_event_read(
    config: &Config,
    option: &RequestOption,
    calendar_id: &str,
    op_user_id: Option<&str>,
) -> Result<(), LarkError> {
    validate_path_id("calendar_id", calendar_id)?;
    if let Some(id) = op_user_id {
        if id.trim().is_empty() || option.user_access_token.is_some() {
            return Err(LarkError::conflict(
                "op_user_id",
                "op_user_id requires a nonblank ID and tenant credentials",
            ));
        }
        validate_tenant_json(config, option)?;
    }
    Ok(())
}

impl<'a> CalendarEventResource<'a> {
    /// Create an event once without a key, retries or redirects.
    /// Use [Self::create_by_query] to supply an idempotency key.
    pub async fn create(
        &self,
        calendar_id: &str,
        body: &CreateEventReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateEventResp, LarkError> {
        self.create_by_query(
            &CreateEventQuery::new(calendar_id, body).user_id_type(user_id_type),
            option,
        )
        .await
    }

    /// Create with a user or tenant token and `calendar:calendar.event:create`.
    ///
    /// Without a key the SDK submits once. With a nonblank key the SDK
    /// retries the original request within the configured attempt budget.
    /// Neither mode follows redirects. Reuse a key only for the same logical
    /// creation in the same app and calendar.
    pub async fn create_by_query(
        &self,
        query: &CreateEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateEventResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("calendar_id", query.calendar_id)?;
        if query
            .idempotency_key
            .is_some_and(|key| key.trim().is_empty())
        {
            return Err(LarkError::missing(
                "idempotency_key",
                "idempotency_key must not be blank",
            ));
        }
        query
            .options
            .validate(query.body.description.as_deref(), http::Method::POST)?;
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/:calendar_id/events",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .query("user_id_type", query.user_id_type)
        .query("idempotency_key", query.idempotency_key)
        .json_body(&event_write::EventWriteBody {
            body: query.body,
            options: query.options,
        })?;
        let request = if query.idempotency_key.is_some() {
            request.retry_same_request()
        } else {
            request.without_replay()
        };
        request
            .send_response::<CalendarEventData, CreateEventResp>()
            .await
    }

    pub async fn get(
        &self,
        calendar_id: &str,
        event_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetEventResp, LarkError> {
        let query = GetEventQuery::new(calendar_id, event_id).user_id_type(user_id_type);
        self.get_by_query(&query, option).await
    }

    pub async fn get_by_query(
        &self,
        query: &GetEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<GetEventResp, LarkError> {
        validate_event_read(self.config, option, query.calendar_id, query.op_user_id)?;
        validate_path_id("event_id", query.event_id)?;
        if query
            .max_attendee_num
            .is_some_and(|n| !(0..=100).contains(&n))
        {
            return Err(LarkError::out_of_range(
                "max_attendee_num",
                "max_attendee_num must be between 0 and 100",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .path_param("event_id", query.event_id)
        .query("need_meeting_settings", query.need_meeting_settings)
        .query("need_attendee", query.need_attendee)
        .query("max_attendee_num", query.max_attendee_num)
        .query("op_user_id", query.op_user_id)
        .query("user_id_type", query.user_id_type)
        .send_response::<CalendarEventData, GetEventResp>()
        .await
    }

    /// Transfers an event's organizer to a user or bot.
    ///
    /// The calling identity must be the current organizer and have the
    /// `calendar:calendar.event:transfer` scope. This irreversible operation
    /// transfers a recurring event's entire series, not an individual
    /// occurrence.
    pub async fn transfer(
        &self,
        calendar_id: &str,
        event_id: &str,
        body: &TransferEventReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let query = TransferEventQuery::new(calendar_id, event_id, body).user_id_type(user_id_type);
        self.transfer_by_query(&query, option).await
    }

    pub async fn transfer_by_query(
        &self,
        query: &TransferEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/calendar/v4/calendars/{}/events/{}/transfer",
            query.calendar_id, query.event_id
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?
        .send_empty()
        .await
    }

    /// Update an event once. Use [Self::patch_by_query] for additional event fields.
    pub async fn patch(
        &self,
        calendar_id: &str,
        event_id: &str,
        body: &PatchEventReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<PatchEventResp, LarkError> {
        self.patch_by_query(
            &PatchEventQuery::new(calendar_id, event_id, body).user_id_type(user_id_type),
            option,
        )
        .await
    }

    /// Update an event with a user or tenant token and `calendar:calendar.event:update`.
    ///
    /// Updates can notify attendees. The SDK sends one request without redirects
    /// or retries, even if the outcome is uncertain.
    pub async fn patch_by_query(
        &self,
        query: &PatchEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<PatchEventResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("calendar_id", query.calendar_id)?;
        validate_path_id("event_id", query.event_id)?;
        query
            .options
            .validate(query.body.description.as_deref(), http::Method::PATCH)?;
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .path_param("event_id", query.event_id)
        .query("user_id_type", query.user_id_type)
        .json_body(&event_write::EventWriteBody {
            body: query.body,
            options: query.options,
        })?
        .without_replay()
        .send_response::<CalendarEventData, PatchEventResp>()
        .await
    }

    /// Delete one event without retries or redirects. Code 193003 remains an error.
    /// Use [Self::delete_if_exists] to accept an already deleted event.
    pub async fn delete(
        &self,
        calendar_id: &str,
        event_id: &str,
        need_notification: Option<bool>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.delete_by_query(
            &DeleteEventQuery::new(calendar_id, event_id).need_notification(need_notification),
            option,
        )
        .await
    }

    /// Delete an event or clean up one exception with a user or tenant token
    /// and `calendar:calendar.event:delete`. Send once without following redirects.
    /// Ordinary deletions notify attendees by default.
    pub async fn delete_by_query(
        &self,
        query: &DeleteEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("calendar_id", query.calendar_id)?;
        validate_path_id("event_id", query.event_id)?;
        if query.delete_exception && query.need_notification != Some(false) {
            return Err(LarkError::conflict(
                "notifications",
                "exception cleanup requires notifications disabled",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .path_param("event_id", query.event_id)
        .query("need_notification", query.need_notification)
        .query("delete_exception", query.delete_exception.then_some(true))
        .without_replay()
        .send_empty()
        .await
    }

    /// Like [Self::delete_by_query], but return [DeleteEventOutcome::AlreadyDeleted]
    /// for Calendar code 193003. This never looks up the event or retries the deletion.
    pub async fn delete_if_exists(
        &self,
        query: &DeleteEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<DeleteEventOutcome, LarkError> {
        match self.delete_by_query(query, option).await {
            Ok(response) => Ok(DeleteEventOutcome::Deleted(Box::new(response))),
            Err(LarkError::Api(error)) if error.code == 193003 => {
                Ok(DeleteEventOutcome::AlreadyDeleted(error))
            }
            Err(error) => Err(error),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn list(
        &self,
        calendar_id: &str,
        page_size: Option<i32>,
        anchor_time: Option<&str>,
        page_token: Option<&str>,
        sync_token: Option<&str>,
        start_time: Option<&str>,
        end_time: Option<&str>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListEventResp, LarkError> {
        let query = ListEventQuery {
            calendar_id,
            op_user_id: None,
            page: PageQuery::from_parts(page_size, page_token),
            anchor_time,
            sync_token,
            start_time,
            end_time,
            user_id_type,
        };
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListEventResp, LarkError> {
        validate_event_read(self.config, option, query.calendar_id, query.op_user_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/calendar/v4/calendars/:calendar_id/events",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .page_query(query.page)
        .query("anchor_time", query.anchor_time)
        .query("sync_token", query.sync_token)
        .query("start_time", query.start_time)
        .query("end_time", query.end_time)
        .query("op_user_id", query.op_user_id)
        .query("user_id_type", query.user_id_type)
        .send_response::<CalendarEventListData, ListEventResp>()
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn instance_view(
        &self,
        calendar_id: &str,
        start_time: Option<&str>,
        end_time: Option<&str>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<InstanceViewResp, LarkError> {
        let query = InstanceViewEventQuery::new(calendar_id)
            .start_time(start_time)
            .end_time(end_time)
            .user_id_type(user_id_type);
        self.instance_view_by_query(&query, option).await
    }

    /// Read one calendar view. Use [Self::instance_view_range] to split large or dense windows.
    pub async fn instance_view_by_query(
        &self,
        query: &InstanceViewEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<InstanceViewResp, LarkError> {
        validate_path_id("calendar_id", query.calendar_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/instance_view",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .query("start_time", query.start_time)
        .query("end_time", query.end_time)
        .query("user_id_type", query.user_id_type)
        .send_response::<InstanceViewData, InstanceViewResp>()
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn instances(
        &self,
        calendar_id: &str,
        event_id: &str,
        start_time: Option<&str>,
        end_time: Option<&str>,
        page_size: Option<i32>,
        page_token: Option<&str>,
        option: &RequestOption,
    ) -> Result<InstancesResp, LarkError> {
        let query = InstancesEventQuery {
            calendar_id,
            event_id,
            page: PageQuery::from_parts(page_size, page_token),
            start_time,
            end_time,
        };
        self.instances_by_query(&query, option).await
    }

    /// Read one page of a recurring series. Use [Self::instances_iterator_by_query] to follow cursors.
    pub async fn instances_by_query(
        &self,
        query: &InstancesEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<InstancesResp, LarkError> {
        validate_path_id("calendar_id", query.calendar_id)?;
        validate_path_id("event_id", query.event_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/instances",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .path_param("event_id", query.event_id)
        .query("start_time", query.start_time)
        .query("end_time", query.end_time)
        .page_query(query.page)
        .send_response::<InstancesData, InstancesResp>()
        .await
    }

    /// Reply with accept, decline or tentative using a user or tenant token
    /// and `calendar:calendar.event:reply`. Send once without retries or redirects.
    pub async fn reply(
        &self,
        calendar_id: &str,
        event_id: &str,
        body: &ReplyEventReqBody,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("calendar_id", calendar_id)?;
        validate_path_id("event_id", event_id)?;
        body.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/reply",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", calendar_id)
        .path_param("event_id", event_id)
        .json_body(body)?
        .without_replay()
        .send_empty()
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn search(
        &self,
        calendar_id: &str,
        body: &SearchEventReqBody,
        user_id_type: Option<&str>,
        page_token: Option<&str>,
        page_size: Option<i32>,
        option: &RequestOption,
    ) -> Result<SearchEventResp, LarkError> {
        let query = SearchEventQuery {
            calendar_id,
            body,
            page: PageQuery::from_parts(page_size, page_token),
            user_id_type,
        };
        self.search_by_query(&query, option).await
    }

    pub async fn search_by_query(
        &self,
        query: &SearchEventQuery<'_>,
        option: &RequestOption,
    ) -> Result<SearchEventResp, LarkError> {
        let path = format!(
            "/open-apis/calendar/v4/calendars/{}/events/search",
            query.calendar_id
        );
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .page_query(query.page)
        .json_body(query.body)?;
        request
            .send_response::<SearchEventData, SearchEventResp>()
            .await
    }

    pub async fn subscription(
        &self,
        calendar_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}/events/subscription");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn unsubscription(
        &self,
        calendar_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}/events/unsubscription");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }
}

pub struct CalendarAttendeeResource<'a> {
    config: &'a Config,
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListAttendeeQuery<'a> {
    pub calendar_id: &'a str,
    pub event_id: &'a str,
    pub page: PageQuery<'a>,
    pub user_id_type: Option<&'a str>,
    /// Read on behalf of a user with tenant credentials.
    pub op_user_id: Option<&'a str>,
    /// Request room form data. Requires event edit access.
    pub need_resource_customization: Option<bool>,
}

impl<'a> ListAttendeeQuery<'a> {
    pub fn new(calendar_id: &'a str, event_id: &'a str) -> Self {
        Self {
            calendar_id,
            event_id,
            page: PageQuery::new(),
            user_id_type: None,
            op_user_id: None,
            need_resource_customization: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    /// Read on behalf of a user with tenant credentials.
    #[must_use]
    pub fn op_user_id(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.op_user_id = value.into();
        self
    }

    /// Request room form data. The platform default is false.
    #[must_use]
    pub fn need_resource_customization(mut self, value: impl Into<Option<bool>>) -> Self {
        self.need_resource_customization = value.into();
        self
    }
}

impl<'a> CalendarAttendeeResource<'a> {
    /// Invite attendees once. Check `data.filtered_users` alongside `data.items`
    /// for users Calendar could not add, even on success.
    pub async fn create(
        &self,
        calendar_id: &str,
        event_id: &str,
        body: &CreateAttendeeReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateAttendeeResp, LarkError> {
        self.create_by_query(
            &CreateAttendeeQuery::new(calendar_id, event_id, body).user_id_type(user_id_type),
            option,
        )
        .await
    }

    /// Invite attendees and return their IDs in `data.items`.
    /// Check [AttendeeListData::filtered_users] even on success.
    ///
    /// Use a user or tenant token with `calendar:calendar.event:update`.
    /// Notifications default to enabled. Sends once without retries or redirects.
    pub async fn create_by_query(
        &self,
        query: &CreateAttendeeQuery<'_>,
        option: &RequestOption,
    ) -> Result<CreateAttendeeResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("calendar_id", query.calendar_id)?;
        validate_path_id("event_id", query.event_id)?;
        query.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/attendees",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .path_param("event_id", query.event_id)
        .query("user_id_type", query.user_id_type)
        .json_body(query)?
        .without_replay()
        .send_response::<AttendeeListData, CreateAttendeeResp>()
        .await
    }

    /// Remove attendees by invitation ID. Sends once.
    pub async fn delete(
        &self,
        calendar_id: &str,
        event_id: &str,
        body: &DeleteAttendeeReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        self.delete_by_query(
            &DeleteAttendeeQuery::new(calendar_id, event_id, body).user_id_type(user_id_type),
            option,
        )
        .await
    }

    /// Remove attendees by invitation ID or typed identity.
    ///
    /// Use a user or tenant token with `calendar:calendar.event:update`.
    /// Notifications default to enabled. Sends once without retries or redirects.
    pub async fn delete_by_query(
        &self,
        query: &DeleteAttendeeQuery<'_>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        validate_path_id("calendar_id", query.calendar_id)?;
        validate_path_id("event_id", query.event_id)?;
        query.validate()?;
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/attendees/batch_delete",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .path_param("event_id", query.event_id)
        .query("user_id_type", query.user_id_type)
        .json_body(query)?
        .without_replay()
        .send_empty()
        .await
    }

    pub async fn list(
        &self,
        calendar_id: &str,
        event_id: &str,
        page_size: Option<i32>,
        page_token: Option<&str>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListAttendeeResp, LarkError> {
        let query = ListAttendeeQuery::new(calendar_id, event_id)
            .page_size(page_size)
            .page_token(page_token)
            .user_id_type(user_id_type);
        self.list_by_query(&query, option).await
    }

    /// Read one page of attendees with a user or tenant token and `calendar:calendar.event:read`.
    /// Calendar treats sizes below 10 as 10. The maximum is 100.
    pub async fn list_by_query(
        &self,
        query: &ListAttendeeQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListAttendeeResp, LarkError> {
        validate_event_read(self.config, option, query.calendar_id, query.op_user_id)?;
        validate_path_id("event_id", query.event_id)?;
        if query.page.page_size.is_some_and(|size| size > 100) {
            return Err(LarkError::out_of_range(
                "page_size",
                "attendee page_size must not exceed 100",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/attendees",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .path_param("event_id", query.event_id)
        .page_query(query.page)
        .query("user_id_type", query.user_id_type)
        .query("op_user_id", query.op_user_id)
        .query(
            "need_resource_customization",
            query.need_resource_customization,
        )
        .send_response::<AttendeeListData, ListAttendeeResp>()
        .await
    }
}

pub struct CalendarAclResource<'a> {
    config: &'a Config,
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListAclQuery<'a> {
    pub calendar_id: &'a str,
    pub page: PageQuery<'a>,
    pub user_id_type: Option<&'a str>,
}

impl<'a> ListAclQuery<'a> {
    pub fn new(calendar_id: &'a str) -> Self {
        Self {
            calendar_id,
            page: PageQuery::new(),
            user_id_type: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

impl<'a> CalendarAclResource<'a> {
    pub async fn create(
        &self,
        calendar_id: &str,
        body: &CreateAclReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateAclResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}/acls");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .json_body(body)?
        .send_response::<CalendarAcl, CreateAclResp>()
        .await
    }

    pub async fn delete(
        &self,
        calendar_id: &str,
        acl_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}/acls/{acl_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn list(
        &self,
        calendar_id: &str,
        user_id_type: Option<&str>,
        page_token: Option<&str>,
        page_size: Option<i32>,
        option: &RequestOption,
    ) -> Result<ListAclResp, LarkError> {
        let query = ListAclQuery {
            calendar_id,
            page: PageQuery::from_parts(page_size, page_token),
            user_id_type,
        };
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListAclQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListAclResp, LarkError> {
        let path = format!(
            "/open-apis/calendar/v4/calendars/{}/acls",
            query.calendar_id
        );
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .page_query(query.page)
        .send_response::<AclListData, ListAclResp>()
        .await
    }

    pub async fn subscription(
        &self,
        calendar_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}/acls/subscription");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .send_empty()
        .await
    }

    pub async fn unsubscription(
        &self,
        calendar_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/calendars/{calendar_id}/acls/unsubscription");
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .send_empty()
        .await
    }
}

pub struct TimeZoneResource<'a> {
    config: &'a Config,
}

#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct ListTimeZoneQuery<'a> {
    pub page: PageQuery<'a>,
}

impl<'a> ListTimeZoneQuery<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }
}

impl<'a> TimeZoneResource<'a> {
    pub async fn list(
        &self,
        page_size: Option<i32>,
        page_token: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListTimeZoneResp, LarkError> {
        let query = ListTimeZoneQuery {
            page: PageQuery::from_parts(page_size, page_token),
        };
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListTimeZoneQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListTimeZoneResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/calendar/v4/timezones",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .page_query(query.page)
        .send_response::<TimeZoneListData, ListTimeZoneResp>()
        .await
    }
}

pub struct ExchangeBindingResource<'a> {
    config: &'a Config,
}

impl<'a> ExchangeBindingResource<'a> {
    pub async fn create(
        &self,
        body: &CreateExchangeBindingReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateExchangeBindingResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/exchange_bindings",
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .json_body(body)?
        .send_response::<ExchangeBinding, CreateExchangeBindingResp>()
        .await
    }

    pub async fn get(
        &self,
        exchange_binding_id: &str,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<GetExchangeBindingResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/exchange_bindings/{exchange_binding_id}");
        RestRequest::new(
            self.config,
            http::Method::GET,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .query("user_id_type", user_id_type)
        .send_response::<ExchangeBinding, GetExchangeBindingResp>()
        .await
    }

    pub async fn delete(
        &self,
        exchange_binding_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/exchange_bindings/{exchange_binding_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::User],
            option,
        )
        .send_empty()
        .await
    }
}

pub struct CalendarSettingResource<'a> {
    config: &'a Config,
}

impl<'a> CalendarSettingResource<'a> {
    pub async fn get(&self, option: &RequestOption) -> Result<GetCalendarSettingResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/calendar/v4/settings",
            vec![AccessTokenType::User],
            option,
        )
        .send_response::<CalendarSetting, GetCalendarSettingResp>()
        .await
    }

    pub async fn patch(
        &self,
        body: &PatchCalendarSettingReqBody,
        option: &RequestOption,
    ) -> Result<PatchCalendarSettingResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::PATCH,
            "/open-apis/calendar/v4/settings",
            vec![AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_response::<CalendarSetting, PatchCalendarSettingResp>()
        .await
    }

    pub async fn generate_caldav_conf(
        &self,
        body: &GenerateCaldavConfReqBody,
        option: &RequestOption,
    ) -> Result<GenerateCaldavConfResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/settings/generate_caldav_conf",
            vec![AccessTokenType::User],
            option,
        )
        .json_body(body)?
        .send_response::<CaldavConfData, GenerateCaldavConfResp>()
        .await
    }
}

pub struct FreeBusyResource<'a> {
    config: &'a Config,
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListFreeBusyQuery<'a> {
    pub body: &'a ListFreeBusyReqBody,
    pub user_id_type: Option<&'a str>,
}

impl<'a> ListFreeBusyQuery<'a> {
    pub fn new(body: &'a ListFreeBusyReqBody) -> Self {
        Self {
            body,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct BatchFreeBusyQuery<'a> {
    pub body: &'a BatchFreeBusyReqBody,
    pub user_id_type: Option<&'a str>,
}

impl<'a> BatchFreeBusyQuery<'a> {
    pub fn new(body: &'a BatchFreeBusyReqBody) -> Self {
        Self {
            body,
            user_id_type: None,
        }
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }
}

impl<'a> FreeBusyResource<'a> {
    pub async fn list(
        &self,
        body: &ListFreeBusyReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListFreeBusyResp, LarkError> {
        let query = ListFreeBusyQuery::new(body).user_id_type(user_id_type);
        self.list_by_query(&query, option).await
    }

    pub async fn list_by_query(
        &self,
        query: &ListFreeBusyQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListFreeBusyResp, LarkError> {
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/freebusy/list",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?;
        request
            .send_response::<FreeBusyData, ListFreeBusyResp>()
            .await
    }

    pub async fn batch(
        &self,
        body: &BatchFreeBusyReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<BatchFreeBusyResp, LarkError> {
        let query = BatchFreeBusyQuery::new(body).user_id_type(user_id_type);
        self.batch_by_query(&query, option).await
    }

    pub async fn batch_by_query(
        &self,
        query: &BatchFreeBusyQuery<'_>,
        option: &RequestOption,
    ) -> Result<BatchFreeBusyResp, LarkError> {
        let request = RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/freebusy/batch",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("user_id_type", query.user_id_type)
        .json_body(query.body)?;
        request
            .send_response::<BatchFreeBusyData, BatchFreeBusyResp>()
            .await
    }
}

pub struct CalendarEventAttendeeChatMemberResource<'a> {
    config: &'a Config,
}

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct ListChatMemberQuery<'a> {
    pub calendar_id: &'a str,
    pub event_id: &'a str,
    pub attendee_id: &'a str,
    pub page: PageQuery<'a>,
    pub user_id_type: Option<&'a str>,
    /// Read on behalf of a user with tenant credentials.
    pub op_user_id: Option<&'a str>,
}

impl<'a> ListChatMemberQuery<'a> {
    pub fn new(calendar_id: &'a str, event_id: &'a str, attendee_id: &'a str) -> Self {
        Self {
            calendar_id,
            event_id,
            attendee_id,
            page: PageQuery::new(),
            user_id_type: None,
            op_user_id: None,
        }
    }

    pub fn page_size(mut self, value: impl Into<Option<i32>>) -> Self {
        self.page.page_size = value.into();
        self
    }

    pub fn page_token(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.page.page_token = value.into();
        self
    }

    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    /// Read on behalf of a user with tenant credentials.
    #[must_use]
    pub fn op_user_id(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.op_user_id = value.into();
        self
    }
}

impl<'a> CalendarEventAttendeeChatMemberResource<'a> {
    #[allow(clippy::too_many_arguments)]
    pub async fn list(
        &self,
        calendar_id: &str,
        event_id: &str,
        attendee_id: &str,
        page_size: Option<i32>,
        page_token: Option<&str>,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<ListChatMemberResp, LarkError> {
        let query = ListChatMemberQuery::new(calendar_id, event_id, attendee_id)
            .page_size(page_size)
            .page_token(page_token)
            .user_id_type(user_id_type);
        self.list_by_query(&query, option).await
    }

    /// Read one page of an invited chat's members using its attendee ID.
    pub async fn list_by_query(
        &self,
        query: &ListChatMemberQuery<'_>,
        option: &RequestOption,
    ) -> Result<ListChatMemberResp, LarkError> {
        validate_event_read(self.config, option, query.calendar_id, query.op_user_id)?;
        validate_path_id("event_id", query.event_id)?;
        validate_path_id("attendee_id", query.attendee_id)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/calendar/v4/calendars/:calendar_id/events/:event_id/attendees/:attendee_id/chat_members",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("calendar_id", query.calendar_id)
        .path_param("event_id", query.event_id)
        .path_param("attendee_id", query.attendee_id)
        .page_query(query.page)
        .query("user_id_type", query.user_id_type)
        .query("op_user_id", query.op_user_id)
        .send_response::<ChatMemberListData, ListChatMemberResp>()
        .await
    }
}

pub struct CalendarEventMeetingChatResource<'a> {
    config: &'a Config,
}

impl<'a> CalendarEventMeetingChatResource<'a> {
    pub async fn create(
        &self,
        calendar_id: &str,
        event_id: &str,
        option: &RequestOption,
    ) -> Result<CreateMeetingChatResp, LarkError> {
        let path = format!(
            "/open-apis/calendar/v4/calendars/{calendar_id}/events/{event_id}/meeting_chat"
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_response::<MeetingChatData, CreateMeetingChatResp>()
        .await
    }

    pub async fn delete(
        &self,
        calendar_id: &str,
        event_id: &str,
        meeting_chat_id: Option<&str>,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!(
            "/open-apis/calendar/v4/calendars/{calendar_id}/events/{event_id}/meeting_chat"
        );
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .query("meeting_chat_id", meeting_chat_id)
        .send_empty()
        .await
    }
}

pub struct CalendarEventMeetingMinuteResource<'a> {
    config: &'a Config,
}

impl<'a> CalendarEventMeetingMinuteResource<'a> {
    pub async fn create(
        &self,
        calendar_id: &str,
        event_id: &str,
        option: &RequestOption,
    ) -> Result<CreateMeetingMinuteResp, LarkError> {
        let path = format!(
            "/open-apis/calendar/v4/calendars/{calendar_id}/events/{event_id}/meeting_minute"
        );
        RestRequest::new(
            self.config,
            http::Method::POST,
            path,
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .send_response::<MeetingMinuteData, CreateMeetingMinuteResp>()
        .await
    }
}

pub struct TimeoffEventResource<'a> {
    config: &'a Config,
}

impl<'a> TimeoffEventResource<'a> {
    pub async fn create(
        &self,
        body: &CreateTimeoffEventReqBody,
        user_id_type: Option<&str>,
        option: &RequestOption,
    ) -> Result<CreateTimeoffEventResp, LarkError> {
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/timeoff_events",
            vec![AccessTokenType::Tenant],
            option,
        )
        .query("user_id_type", user_id_type)
        .json_body(body)?
        .send_response::<TimeoffEventData, CreateTimeoffEventResp>()
        .await
    }

    pub async fn delete(
        &self,
        timeoff_event_id: &str,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let path = format!("/open-apis/calendar/v4/timeoff_events/{timeoff_event_id}");
        RestRequest::new(
            self.config,
            http::Method::DELETE,
            path,
            vec![AccessTokenType::Tenant],
            option,
        )
        .send_empty()
        .await
    }
}

// ── Version struct ──

pub struct V4<'a> {
    pub calendar: CalendarResource<'a>,
    pub event: CalendarEventResource<'a>,
    pub attendee: CalendarAttendeeResource<'a>,
    pub acl: CalendarAclResource<'a>,
    pub timezone: TimeZoneResource<'a>,
    pub exchange_binding: ExchangeBindingResource<'a>,
    pub setting: CalendarSettingResource<'a>,
    pub freebusy: FreeBusyResource<'a>,
    pub attendee_chat_member: CalendarEventAttendeeChatMemberResource<'a>,
    pub meeting_chat: CalendarEventMeetingChatResource<'a>,
    pub meeting_minute: CalendarEventMeetingMinuteResource<'a>,
    pub timeoff_event: TimeoffEventResource<'a>,
}

impl<'a> V4<'a> {
    pub fn new(config: &'a Config) -> Self {
        Self {
            calendar: CalendarResource { config },
            event: CalendarEventResource { config },
            attendee: CalendarAttendeeResource { config },
            acl: CalendarAclResource { config },
            timezone: TimeZoneResource { config },
            exchange_binding: ExchangeBindingResource { config },
            setting: CalendarSettingResource { config },
            freebusy: FreeBusyResource { config },
            attendee_chat_member: CalendarEventAttendeeChatMemberResource { config },
            meeting_chat: CalendarEventMeetingChatResource { config },
            meeting_minute: CalendarEventMeetingMinuteResource { config },
            timeoff_event: TimeoffEventResource { config },
        }
    }
}
