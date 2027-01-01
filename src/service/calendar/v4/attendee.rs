use serde::Serialize;

use super::{CreateAttendeeReqBody, DeleteAttendeeReqBody, EventAttendee};
use crate::error::LarkError;

/// Identify one invitee without looking up an event-specific attendee ID.
#[derive(Clone, Copy, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum AttendeeIdentity<'a> {
    /// A user in the request's `user_id_type` namespace.
    User {
        /// User ID.
        user_id: &'a str,
    },
    /// A group chat.
    Chat {
        /// Chat ID, distinct from the attendee ID.
        chat_id: &'a str,
    },
    /// A meeting room.
    Resource {
        /// Room ID.
        room_id: &'a str,
    },
    /// An external guest.
    ThirdParty {
        /// Guest email address.
        third_party_email: &'a str,
    },
}

impl AttendeeIdentity<'_> {
    fn value(&self) -> &str {
        match self {
            Self::User { user_id } => user_id,
            Self::Chat { chat_id } => chat_id,
            Self::Resource { room_id } => room_id,
            Self::ThirdParty { third_party_email } => third_party_email,
        }
    }
}

impl EventAttendee {
    /// Build an invitation. Set `operate_id` for a room on an app-created event.
    pub fn new(identity: AttendeeIdentity<'_>) -> Self {
        let mut attendee = Self::default();
        let kind = match identity {
            AttendeeIdentity::User { user_id } => {
                attendee.user_id = Some(user_id.into());
                "user"
            }
            AttendeeIdentity::Chat { chat_id } => {
                attendee.chat_id = Some(chat_id.into());
                "chat"
            }
            AttendeeIdentity::Resource { room_id } => {
                attendee.room_id = Some(room_id.into());
                "resource"
            }
            AttendeeIdentity::ThirdParty { third_party_email } => {
                attendee.third_party_email = Some(third_party_email.into());
                "third_party"
            }
        };
        attendee.type_ = Some(kind.into());
        attendee
    }
}

/// Invite up to 1,000 attendees, including at most 100 meeting rooms.
/// The platform sends notifications by default.
#[derive(Clone, Copy, Serialize)]
#[must_use]
pub struct CreateAttendeeQuery<'a> {
    #[serde(skip)]
    pub(super) calendar_id: &'a str,
    #[serde(skip)]
    pub(super) event_id: &'a str,
    #[serde(skip)]
    pub(super) user_id_type: Option<&'a str>,
    #[serde(flatten)]
    body: &'a CreateAttendeeReqBody,
    #[serde(skip_serializing_if = "Option::is_none")]
    add_operator_to_attendee: Option<bool>,
}

impl<'a> CreateAttendeeQuery<'a> {
    /// Use the supplied invitations and notification settings.
    pub fn new(calendar_id: &'a str, event_id: &'a str, body: &'a CreateAttendeeReqBody) -> Self {
        Self {
            calendar_id,
            event_id,
            body,
            user_id_type: None,
            add_operator_to_attendee: None,
        }
    }

    /// Select the ID type for users and room contacts.
    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    /// Invite the room contact (`operate_id`) as an attendee. Defaults to true.
    pub fn add_operator_to_attendee(mut self, value: impl Into<Option<bool>>) -> Self {
        self.add_operator_to_attendee = value.into();
        self
    }

    pub(super) fn validate(&self) -> Result<(), LarkError> {
        let attendees = self.body.attendees.as_deref().unwrap_or_default();
        if !(1..=1000).contains(&attendees.len()) {
            return Err(LarkError::out_of_range(
                "attendees",
                "expected 1 to 1000 attendees",
            ));
        }
        let mut rooms = 0;
        for attendee in attendees {
            let ids = [
                ("user", &attendee.user_id),
                ("chat", &attendee.chat_id),
                ("resource", &attendee.room_id),
                ("third_party", &attendee.third_party_email),
            ];
            // The catalog allows an omitted type. Keep the original body
            // intact, but still count rooms and reject ambiguous invitations.
            let mut supplied = ids.into_iter().filter_map(|(kind, id)| {
                id.as_deref()
                    .filter(|value| !value.trim().is_empty())
                    .map(|_| kind)
            });
            let Some(kind) = supplied.next() else {
                return Err(LarkError::missing(
                    "attendee_id",
                    "missing attendee identity",
                ));
            };
            if supplied.next().is_some() || attendee.type_.as_deref().is_some_and(|t| t != kind) {
                return Err(LarkError::conflict(
                    "attendee_id",
                    "conflicting attendee identity",
                ));
            }
            if kind == "resource" {
                rooms += 1;
            }
        }
        if rooms > 100 {
            return Err(LarkError::out_of_range(
                "rooms",
                "expected at most 100 rooms",
            ));
        }
        Ok(())
    }
}

/// Remove up to 500 attendees by attendee ID, typed identity or both.
/// The platform sends notifications by default.
#[derive(Clone, Copy, Serialize)]
#[must_use]
pub struct DeleteAttendeeQuery<'a> {
    #[serde(skip)]
    pub(super) calendar_id: &'a str,
    #[serde(skip)]
    pub(super) event_id: &'a str,
    #[serde(skip)]
    pub(super) user_id_type: Option<&'a str>,
    #[serde(flatten)]
    body: &'a DeleteAttendeeReqBody,
    #[serde(skip_serializing_if = "Option::is_none")]
    delete_ids: Option<&'a [AttendeeIdentity<'a>]>,
}

impl<'a> DeleteAttendeeQuery<'a> {
    /// Use any attendee IDs and notification settings supplied in the body.
    pub fn new(calendar_id: &'a str, event_id: &'a str, body: &'a DeleteAttendeeReqBody) -> Self {
        Self {
            calendar_id,
            event_id,
            body,
            user_id_type: None,
            delete_ids: None,
        }
    }

    /// Select the ID type for users.
    pub fn user_id_type(mut self, value: impl Into<Option<&'a str>>) -> Self {
        self.user_id_type = value.into();
        self
    }

    /// Include these identities alongside the body's `attendee_ids`.
    pub fn delete_ids(mut self, ids: &'a [AttendeeIdentity<'a>]) -> Self {
        self.delete_ids = Some(ids);
        self
    }

    pub(super) fn validate(&self) -> Result<(), LarkError> {
        let ids = self.body.attendee_ids.as_deref().unwrap_or_default();
        let identities = self.delete_ids.unwrap_or_default();
        if !(1..=500).contains(&(ids.len() + identities.len())) {
            return Err(LarkError::out_of_range(
                "attendees",
                "expected 1 to 500 attendees across attendee_ids and delete_ids",
            ));
        }
        if ids.iter().any(|id| id.trim().is_empty())
            || identities
                .iter()
                .any(|identity| identity.value().trim().is_empty())
        {
            return Err(LarkError::missing(
                "attendee_ids",
                "attendee identifiers must not be blank",
            ));
        }
        Ok(())
    }
}
