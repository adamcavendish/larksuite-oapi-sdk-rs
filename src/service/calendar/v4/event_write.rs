use serde::Serialize;

use super::{CheckInTime, EventCheckIn, Instance, PatchEventReqBody, ReplyEventReqBody};
use crate::error::LarkError;
use crate::resp::CodeError;
use crate::service::common::{EmptyResp, validate_path_id};

/// An uploaded Calendar file to attach, or an existing attachment to remove.
#[derive(Clone, Copy, Serialize)]
#[must_use]
pub struct EventAttachmentChange<'a> {
    file_token: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_deleted: Option<bool>,
}

impl<'a> EventAttachmentChange<'a> {
    /// Attach a file uploaded with parent type `calendar` and this calendar's ID.
    pub fn add(file_token: &'a str) -> Self {
        Self {
            file_token,
            is_deleted: None,
        }
    }

    /// Remove an attachment by file token. Only valid for updates.
    pub fn remove(file_token: &'a str) -> Self {
        Self {
            file_token,
            is_deleted: Some(true),
        }
    }
}

impl EventCheckIn {
    /// Enable or disable check-in. Omitted times use platform defaults.
    pub fn new(enabled: bool) -> Self {
        Self {
            enable_check_in: Some(enabled),
            ..Self::default()
        }
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.enable_check_in.is_none() {
            return Err(LarkError::missing_parameter("enable_check_in"));
        }
        let start = self
            .check_in_start_time
            .as_ref()
            .map(CheckInTime::offset)
            .transpose()?;
        let end = self
            .check_in_end_time
            .as_ref()
            .map(CheckInTime::offset)
            .transpose()?;
        if let (Some((start_anchor, start_offset)), Some((end_anchor, end_offset))) = (start, end) {
            // The event duration may be unknown on PATCH. Only reject a window
            // that is invalid for every positive event duration.
            if start_anchor >= end_anchor && start_offset >= end_offset {
                return Err(LarkError::conflict(
                    "check_in",
                    "check-in must open before it closes",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Anchor {
    Start,
    End,
}

impl CheckInTime {
    /// Use `before_event_start`, `after_event_start` or `after_event_end`.
    /// Minutes must be 0, 5, 15, 30 or 60. Before the start, zero is invalid.
    pub fn new(time_type: impl Into<String>, minutes: i32) -> Self {
        Self {
            time_type: Some(time_type.into()),
            duration: Some(minutes),
        }
    }

    fn offset(&self) -> Result<(Anchor, i32), LarkError> {
        let Some(minutes @ (0 | 5 | 15 | 30 | 60)) = self.duration else {
            return Err(LarkError::out_of_range(
                "duration",
                "invalid check-in duration in minutes",
            ));
        };
        match self.time_type.as_deref() {
            Some("before_event_start") if minutes > 0 => Ok((Anchor::Start, -minutes)),
            Some("after_event_start") => Ok((Anchor::Start, minutes)),
            Some("after_event_end") => Ok((Anchor::End, minutes)),
            _ => Err(LarkError::invalid(
                "check_in",
                "invalid check-in time type or offset",
            )),
        }
    }
}

/// Optional JSON fields shared by event creation and updates.
/// Omitted fields stay absent from the request.
#[derive(Clone, Copy, Default, Serialize)]
#[must_use]
pub struct EventWriteOptions<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    description_rich: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attachments: Option<&'a [EventAttachmentChange<'a>]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    event_check_in: Option<&'a EventCheckIn>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<&'a str>,
}

impl<'a> EventWriteOptions<'a> {
    /// Start with no additional event fields.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set a Markdown description. Leave the body's plain `description` unset.
    pub fn description_rich(mut self, markdown: &'a str) -> Self {
        self.description_rich = Some(markdown);
        self
    }

    /// Supply attachment changes. The platform limits attachments to 25 MB in total.
    pub fn attachments(mut self, changes: &'a [EventAttachmentChange<'a>]) -> Self {
        self.attachments = Some(changes);
        self
    }

    /// Configure check-in, including optional opening, closing and notification settings.
    pub fn event_check_in(mut self, settings: &'a EventCheckIn) -> Self {
        self.event_check_in = Some(settings);
        self
    }

    /// Set the event's source string.
    pub fn source(mut self, source: &'a str) -> Self {
        self.source = Some(source);
        self
    }

    pub(super) fn validate(
        &self,
        description: Option<&str>,
        method: http::Method,
    ) -> Result<(), LarkError> {
        if description.is_some() && self.description_rich.is_some() {
            return Err(LarkError::conflict(
                "description_rich",
                "description and description_rich are mutually exclusive",
            ));
        }
        for change in self.attachments.unwrap_or_default() {
            if change.file_token.trim().is_empty() {
                return Err(LarkError::missing(
                    "file_token",
                    "file_token must not be blank",
                ));
            }
            if method == http::Method::POST && change.is_deleted == Some(true) {
                return Err(LarkError::conflict(
                    "attachments",
                    "cannot remove attachments during creation",
                ));
            }
        }
        if let Some(settings) = self.event_check_in {
            settings.validate()?;
        }
        Ok(())
    }
}

#[derive(Serialize)]
pub(super) struct EventWriteBody<'a, T> {
    #[serde(flatten)]
    pub(super) body: &'a T,
    #[serde(flatten)]
    pub(super) options: EventWriteOptions<'a>,
}

/// Update fields on an existing event, optionally including rich text and attachments.
#[derive(Clone, Copy)]
#[must_use]
pub struct PatchEventQuery<'a> {
    pub(super) calendar_id: &'a str,
    pub(super) event_id: &'a str,
    pub(super) body: &'a PatchEventReqBody,
    pub(super) user_id_type: Option<&'a str>,
    pub(super) options: EventWriteOptions<'a>,
}

impl<'a> PatchEventQuery<'a> {
    /// Identify the calendar and event to update.
    pub fn new(calendar_id: &'a str, event_id: &'a str, body: &'a PatchEventReqBody) -> Self {
        Self {
            calendar_id,
            event_id,
            body,
            user_id_type: None,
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
}

/// Delete one event or explicitly clear one recurring exception.
#[derive(Clone, Copy)]
#[must_use]
pub struct DeleteEventQuery<'a> {
    pub(super) calendar_id: &'a str,
    pub(super) event_id: &'a str,
    pub(super) need_notification: Option<bool>,
    pub(super) delete_exception: bool,
}

impl<'a> DeleteEventQuery<'a> {
    /// Delete an event normally. Cancelling an occurrence retains its placeholder.
    pub fn new(calendar_id: &'a str, event_id: &'a str) -> Self {
        Self {
            calendar_id,
            event_id,
            need_notification: None,
            delete_exception: false,
        }
    }

    /// Control attendee notifications for a normal deletion. Defaults to true.
    /// Exception cleanup requires an explicit false and sets it automatically.
    pub fn need_notification(mut self, value: impl Into<Option<bool>>) -> Self {
        self.need_notification = value.into();
        self
    }

    /// Clear a single exception, including a cancelled placeholder, without notifying attendees.
    ///
    /// Use only when preparing a series-wide change. Clearing the exception
    /// can make the original occurrence visible again. The SDK uses the supplied
    /// instance without reading the series or changing its master event.
    pub fn for_exception_cleanup(
        calendar_id: &'a str,
        instance: &'a Instance,
    ) -> Result<Self, LarkError> {
        let Some(event_id) = instance.event_id.as_deref() else {
            return Err(LarkError::missing("event_id", "missing exception event_id"));
        };
        validate_path_id("calendar_id", calendar_id)?;
        validate_path_id("event_id", event_id)?;
        if instance.is_exception != Some(true)
            || instance.recurring_event_id.as_deref() == Some(event_id)
        {
            return Err(LarkError::invalid(
                "event",
                "expected a recurring event exception",
            ));
        }
        Ok(Self {
            calendar_id,
            event_id,
            need_notification: Some(false),
            delete_exception: true,
        })
    }
}

/// Result of [super::CalendarEventResource::delete_if_exists].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum DeleteEventOutcome {
    /// Calendar accepted the deletion.
    Deleted(Box<EmptyResp>),
    /// Calendar returned code 193003. Retain the sanitized error and diagnostic ID.
    AlreadyDeleted(Box<CodeError>),
}

/// A response to a calendar invitation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RsvpStatus {
    /// Accept the invitation.
    Accept,
    /// Decline the invitation.
    Decline,
    /// Indicate tentative attendance.
    Tentative,
}

impl RsvpStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Accept => "accept",
            Self::Decline => "decline",
            Self::Tentative => "tentative",
        }
    }
}

impl ReplyEventReqBody {
    /// Build a reply with a supported RSVP status.
    pub fn new(status: RsvpStatus) -> Self {
        Self {
            rsvp_status: Some(status.as_str().into()),
        }
    }

    pub(super) fn validate(&self) -> Result<(), LarkError> {
        if ![
            RsvpStatus::Accept,
            RsvpStatus::Decline,
            RsvpStatus::Tentative,
        ]
        .iter()
        .any(|status| self.rsvp_status.as_deref() == Some(status.as_str()))
        {
            return Err(LarkError::invalid(
                "rsvp",
                "expected an accept, decline or tentative RSVP",
            ));
        }
        Ok(())
    }
}
