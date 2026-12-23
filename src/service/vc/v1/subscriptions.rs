use super::{MeetingResource, V1};
use crate::config::Config;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::EmptyResp;
use crate::service::event_subscription::change_subscription;

/// A meeting event scoped to the subscribed participant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParticipantMeetingEvent {
    /// A meeting associated with the user started.
    Started,
    /// The user joined the meeting.
    Joined,
    /// A meeting the user participated in ended.
    Ended,
}

impl ParticipantMeetingEvent {
    fn event_type(self) -> &'static str {
        match self {
            Self::Started => "vc.meeting.participant_meeting_started_v1",
            Self::Joined => "vc.meeting.participant_meeting_joined_v1",
            Self::Ended => "vc.meeting.participant_meeting_ended_v1",
        }
    }
}

/// An event from a recording device connected to Feishu software.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RecordingEvent {
    /// The recording started.
    Started,
    /// A batch of transcript items became available.
    TranscriptGenerated,
    /// The recording ended and finished uploading.
    Ended,
}

impl RecordingEvent {
    fn event_type(self) -> &'static str {
        match self {
            Self::Started => "vc.recording.recording_started_v1",
            Self::TranscriptGenerated => "vc.recording.recording_transcript_generated_v1",
            Self::Ended => "vc.recording.recording_ended_v1",
        }
    }
}

/// User subscriptions for generated meeting notes.
pub struct NoteResource<'a> {
    config: &'a Config,
}

/// User subscriptions for recording devices (`recording_bean`).
pub struct RecordingResource<'a> {
    config: &'a Config,
}

impl<'a> V1<'a> {
    /// Manage meeting note subscriptions.
    pub fn note(&self) -> NoteResource<'a> {
        NoteResource {
            config: self.meeting.config,
        }
    }

    /// Manage device events independently of meeting recording controls.
    pub fn recording(&self) -> RecordingResource<'a> {
        RecordingResource {
            config: self.meeting.config,
        }
    }
}

impl MeetingResource<'_> {
    /// Subscribe the current user to a participant event.
    ///
    /// Requires a user token and `vc:meeting.meetingevent:read`.
    /// Sends one request without retries or redirects.
    pub async fn subscribe(
        &self,
        event: ParticipantMeetingEvent,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        change_subscription(
            self.config,
            "/open-apis/vc/v1/meetings/subscription",
            event.event_type(),
            option,
        )
        .await
    }

    /// Unsubscribe the current user from a participant event.
    ///
    /// Requires a user token and `vc:meeting.meetingevent:read`.
    /// Sends one request without retries or redirects.
    pub async fn unsubscribe(
        &self,
        event: ParticipantMeetingEvent,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        change_subscription(
            self.config,
            "/open-apis/vc/v1/meetings/unsubscription",
            event.event_type(),
            option,
        )
        .await
    }
}

impl NoteResource<'_> {
    /// Subscribe the current user to note generation events.
    ///
    /// Requires a user token and `vc:note:read`.
    /// Sends one request without retries or redirects.
    pub async fn subscribe_generated(
        &self,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        change_subscription(
            self.config,
            "/open-apis/vc/v1/notes/subscription",
            "vc.note.generated_v1",
            option,
        )
        .await
    }

    /// Unsubscribe the current user from note generation events.
    ///
    /// Requires a user token and `vc:note:read`.
    /// Sends one request without retries or redirects.
    pub async fn unsubscribe_generated(
        &self,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        change_subscription(
            self.config,
            "/open-apis/vc/v1/notes/unsubscription",
            "vc.note.generated_v1",
            option,
        )
        .await
    }
}

impl RecordingResource<'_> {
    /// Subscribe the current user to a recording device event.
    ///
    /// Requires a user token and `vc:recording:read`.
    /// Sends one request without retries or redirects.
    pub async fn subscribe(
        &self,
        event: RecordingEvent,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        change_subscription(
            self.config,
            "/open-apis/vc/v1/recordings/subscription",
            event.event_type(),
            option,
        )
        .await
    }

    /// Unsubscribe the current user from a recording device event.
    ///
    /// Requires a user token and `vc:recording:read`.
    /// Sends one request without retries or redirects.
    pub async fn unsubscribe(
        &self,
        event: RecordingEvent,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        change_subscription(
            self.config,
            "/open-apis/vc/v1/recordings/unsubscription",
            event.event_type(),
            option,
        )
        .await
    }
}
