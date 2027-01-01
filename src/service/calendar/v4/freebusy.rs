//! Scheduling suggestions and meeting room queries.

use serde::{Deserialize, Serialize};

use super::FreeBusyResource;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_user_or_tenant_json};

/// An RFC 3339 time range to exclude from scheduling suggestions.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct ExcludedEventTime<'a> {
    pub event_start_time: &'a str,
    pub event_end_time: &'a str,
}

impl<'a> ExcludedEventTime<'a> {
    pub fn new(start: &'a str, end: &'a str) -> Self {
        Self {
            event_start_time: start,
            event_end_time: end,
        }
    }
}

/// An explicit search window. Only the supplied users and chats are sent.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct SuggestTimesRequest<'a> {
    pub search_start_time: &'a str,
    pub search_end_time: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_rrule: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendee_user_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendee_chat_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excluded_event_times: Option<&'a [ExcludedEventTime<'a>]>,
}

impl<'a> SuggestTimesRequest<'a> {
    /// Pass RFC 3339 timestamps with their original UTC offsets.
    pub fn new(start: &'a str, end: &'a str) -> Self {
        Self {
            search_start_time: start,
            search_end_time: end,
            duration_minutes: None,
            timezone: None,
            event_rrule: None,
            attendee_user_ids: None,
            attendee_chat_ids: None,
            excluded_event_times: None,
        }
    }

    pub fn duration_minutes(mut self, minutes: u32) -> Self {
        self.duration_minutes = Some(minutes);
        self
    }

    pub fn timezone(mut self, timezone: &'a str) -> Self {
        self.timezone = Some(timezone);
        self
    }

    pub fn event_rrule(mut self, rule: &'a str) -> Self {
        self.event_rrule = Some(rule);
        self
    }

    pub fn attendee_user_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.attendee_user_ids = Some(ids);
        self
    }

    pub fn attendee_chat_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.attendee_chat_ids = Some(ids);
        self
    }

    pub fn excluded_event_times(mut self, times: &'a [ExcludedEventTime<'a>]) -> Self {
        self.excluded_event_times = Some(times);
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SuggestedTime {
    pub event_start_time: Option<String>,
    pub event_end_time: Option<String>,
    pub recommend_reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct SuggestTimesRespData {
    pub suggestions: Option<Vec<SuggestedTime>>,
    pub ai_action_guidance: Option<String>,
}

/// Search for rooms for one time slot, optionally including a recurrence rule.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct FindRoomsRequest<'a> {
    pub event_start_time: &'a str,
    pub event_end_time: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub building: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub floor: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_name: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_capacity: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_capacity: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_rrule: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendee_user_ids: Option<&'a [&'a str]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attendee_chat_ids: Option<&'a [&'a str]>,
}

impl<'a> FindRoomsRequest<'a> {
    /// Pass the event start and end as RFC 3339 timestamps.
    pub fn new(start: &'a str, end: &'a str) -> Self {
        Self {
            event_start_time: start,
            event_end_time: end,
            city: None,
            building: None,
            floor: None,
            room_name: None,
            min_capacity: None,
            max_capacity: None,
            timezone: None,
            event_rrule: None,
            attendee_user_ids: None,
            attendee_chat_ids: None,
        }
    }

    pub fn city(mut self, city: &'a str) -> Self {
        self.city = Some(city);
        self
    }

    pub fn building(mut self, building: &'a str) -> Self {
        self.building = Some(building);
        self
    }

    pub fn floor(mut self, floor: &'a str) -> Self {
        self.floor = Some(floor);
        self
    }

    pub fn room_name(mut self, name: &'a str) -> Self {
        self.room_name = Some(name);
        self
    }

    pub fn min_capacity(mut self, capacity: u32) -> Self {
        self.min_capacity = Some(capacity);
        self
    }

    pub fn max_capacity(mut self, capacity: u32) -> Self {
        self.max_capacity = Some(capacity);
        self
    }

    pub fn timezone(mut self, timezone: &'a str) -> Self {
        self.timezone = Some(timezone);
        self
    }

    pub fn event_rrule(mut self, rule: &'a str) -> Self {
        self.event_rrule = Some(rule);
        self
    }

    pub fn attendee_user_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.attendee_user_ids = Some(ids);
        self
    }

    pub fn attendee_chat_ids(mut self, ids: &'a [&'a str]) -> Self {
        self.attendee_chat_ids = Some(ids);
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct AvailableRoom {
    pub room_id: Option<String>,
    pub room_name: Option<String>,
    pub capacity: Option<u32>,
    pub reserve_until_time: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct FindRoomsRespData {
    pub available_rooms: Option<Vec<AvailableRoom>>,
}

/// Check a proposed change to an existing event without modifying it.
#[derive(Debug, Clone, Copy, Serialize)]
#[non_exhaustive]
pub struct CheckRoomAvailabilityRequest<'a> {
    pub calendar_id: &'a str,
    pub event_id: &'a str,
    pub start_time: &'a str,
    pub end_time: &'a str,
    pub room_ids: &'a [&'a str],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_timezone: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub event_rrule: Option<&'a str>,
}

impl<'a> CheckRoomAvailabilityRequest<'a> {
    /// Supply the proposed RFC 3339 times and the rooms to check.
    pub fn new(
        calendar_id: &'a str,
        event_id: &'a str,
        start_time: &'a str,
        end_time: &'a str,
        room_ids: &'a [&'a str],
    ) -> Self {
        Self {
            calendar_id,
            event_id,
            start_time,
            end_time,
            room_ids,
            start_timezone: None,
            event_rrule: None,
        }
    }

    pub fn start_timezone(mut self, timezone: &'a str) -> Self {
        self.start_timezone = Some(timezone);
        self
    }

    pub fn event_rrule(mut self, rule: &'a str) -> Self {
        self.event_rrule = Some(rule);
        self
    }
}

/// Booking limits as supplied by the platform, including string-encoded seconds.
#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RoomStrategy {
    pub single_max_duration: Option<String>,
    pub max_advance_booking_time: Option<String>,
    pub daily_start_time: Option<String>,
    pub daily_end_time: Option<String>,
    pub timezone: Option<String>,
    pub daily_advance_window_release_time: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RoomRequisition {
    pub start_time: Option<String>,
    pub end_time: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RoomApprovalInfo {
    pub approval_mode: Option<String>,
    /// Seconds encoded as a string for duration-based approvals.
    pub approval_duration_threshold: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct RoomAvailability {
    pub room_id: Option<String>,
    pub room_name: Option<String>,
    /// Only `available` indicates availability. Preserve `need_approval` and unknown states.
    pub status: Option<String>,
    pub unavailable_reason_type: Option<String>,
    pub room_strategy: Option<RoomStrategy>,
    pub room_requisition: Option<RoomRequisition>,
    pub room_approval_info: Option<RoomApprovalInfo>,
}

#[derive(Debug, Clone, Deserialize)]
#[non_exhaustive]
pub struct CheckRoomAvailabilityRespData {
    #[serde(rename = "room_availabilitys")]
    pub room_availabilities: Option<Vec<RoomAvailability>>,
}

impl_resp!(SuggestTimesResp, SuggestTimesRespData);
impl_resp!(FindRoomsResp, FindRoomsRespData);
impl_resp!(CheckRoomAvailabilityResp, CheckRoomAvailabilityRespData);

fn check_times(start: &str, end: &str) -> Result<(), LarkError> {
    if start.trim().is_empty() || end.trim().is_empty() {
        return Err(LarkError::missing(
            "time_range",
            "start and end times are required",
        ));
    }
    Ok(())
}

impl FreeBusyResource<'_> {
    /// Get suggested times with a user or tenant token and `calendar:calendar.free_busy:read`.
    pub async fn suggest_times(
        &self,
        request: &SuggestTimesRequest<'_>,
        option: &RequestOption,
    ) -> Result<SuggestTimesResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        check_times(request.search_start_time, request.search_end_time)?;
        for time in request.excluded_event_times.unwrap_or_default() {
            check_times(time.event_start_time, time.event_end_time)?;
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/freebusy/suggestion",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(request)?
        .send_response::<SuggestTimesRespData, SuggestTimesResp>()
        .await
    }

    /// Find candidate rooms with a user or tenant token and `calendar:calendar.free_busy:read`.
    /// This query does not reserve a room.
    pub async fn find_rooms(
        &self,
        request: &FindRoomsRequest<'_>,
        option: &RequestOption,
    ) -> Result<FindRoomsResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        check_times(request.event_start_time, request.event_end_time)?;
        if let (Some(min), Some(max)) = (request.min_capacity, request.max_capacity)
            && min > max
        {
            return Err(LarkError::conflict(
                "min_capacity",
                "min_capacity exceeds max_capacity",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/freebusy/room_find",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(request)?
        .send_response::<FindRoomsRespData, FindRoomsResp>()
        .await
    }

    /// Check rooms for an existing event using a user or tenant token.
    /// This read runs independently of event updates and approval requests.
    pub async fn check_room_availability(
        &self,
        request: &CheckRoomAvailabilityRequest<'_>,
        option: &RequestOption,
    ) -> Result<CheckRoomAvailabilityResp, LarkError> {
        validate_user_or_tenant_json(self.config, option)?;
        check_times(request.start_time, request.end_time)?;
        if request.calendar_id.trim().is_empty() || request.event_id.trim().is_empty() {
            return Err(LarkError::missing(
                "event_id",
                "calendar_id and event_id are required",
            ));
        }
        if request.room_ids.is_empty() || request.room_ids.iter().any(|id| id.trim().is_empty()) {
            return Err(LarkError::invalid(
                "room_ids",
                "room_ids must contain nonempty IDs",
            ));
        }
        RestRequest::new(
            self.config,
            http::Method::POST,
            "/open-apis/calendar/v4/freebusy/room_availability_check",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .json_body(request)?
        .send_response::<CheckRoomAvailabilityRespData, CheckRoomAvailabilityResp>()
        .await
    }
}
