//! Validated identifiers shared by IM, callbacks, cards and document reads.
//!
//! Parse external values once. Pass the resulting concrete type to SDK
//! operations. Identifiers serialize as the original string and redact their
//! value in `Debug`. They establish neither ownership nor permission.
//!
//! Incoming messages use [ReceivedId] so that one malformed field cannot
//! discard an entire page. Use [MessageIds] to check the relationships on
//! the message selected by the application.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::service::common::validate_path_id;
use crate::{JsonValue, LarkError};

macro_rules! identifier {
    ($(#[$meta:meta])* $name:ident, $field:literal $(, $check:path)?) => {
        $(#[$meta])*
        #[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String")]
        pub struct $name(String);

        redacted_debug!($name);

        impl $name {
            /// Borrow the exact, unescaped value.
            pub fn as_str(&self) -> &str {
                &self.0
            }

            /// Recover the original string without copying it.
            pub fn into_string(self) -> String {
                self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = LarkError;

            fn try_from(value: String) -> Result<Self, LarkError> {
                validate_path_id($field, &value)?;
                $(
                    if !$check(&value) {
                        return Err(LarkError::invalid_parameter($field));
                    }
                )?
                Ok(Self(value))
            }
        }

        impl FromStr for $name {
            type Err = LarkError;

            fn from_str(value: &str) -> Result<Self, LarkError> {
                Self::try_from(value.to_owned())
            }
        }
    };
}

identifier!(
    /// One IM message, including a reply target or the root of a topic.
    MessageId,
    "message_id"
);
identifier!(
    /// A batch send job, distinct from the individual messages it delivers.
    BatchMessageId,
    "batch_message_id"
);
identifier!(
    /// A conversation, including a group or direct chat.
    ChatId,
    "chat_id"
);
identifier!(
    /// A topic used for thread history and forwarding.
    ThreadId,
    "thread_id"
);
identifier!(
    /// A person in the namespace of an application.
    OpenId,
    "open_id"
);
identifier!(
    /// A person in the namespace of a tenant.
    UserId,
    "user_id"
);
identifier!(
    /// A person across applications belonging to the same developer.
    UnionId,
    "union_id"
);
identifier!(
    /// An application, including one acting as a bot.
    AppId,
    "app_id"
);
identifier!(
    /// The bot's open identifier as returned in IM sender metadata.
    OpenBotId,
    "open_bot_id"
);
identifier!(
    /// A Docx document whose plain text can be read.
    DocumentId,
    "document_id"
);
identifier!(
    /// A CardKit entity ID of at most 20 characters.
    CardId,
    "card_id",
    CardId::is_valid
);
identifier!(
    /// A CardKit element. The first byte must be an ASCII letter. Remaining
    /// bytes may also be digits or underscores. At most 20 bytes are allowed.
    ElementId,
    "element_id",
    ElementId::is_valid
);
identifier!(
    /// A published Card Builder template.
    TemplateId,
    "template_id"
);
identifier!(
    /// An instance of a published template.
    InstanceId,
    "instance_id"
);
identifier!(
    /// An IM image resource or a media cover.
    ImageKey,
    "image_key"
);
identifier!(
    /// An IM file, audio clip, video or sticker.
    FileKey,
    "file_key"
);
identifier!(
    /// One reaction on a particular message.
    ReactionId,
    "reaction_id"
);

impl CardId {
    fn is_valid(value: &str) -> bool {
        value.chars().count() <= 20
    }
}

impl ElementId {
    pub(crate) fn is_valid(value: &str) -> bool {
        value.len() <= 20
            && value
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphabetic)
            && value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    }
}

/// An identifier in a server payload. The original field, including empty
/// strings and unrecognized values, survives a round trip through serde.
/// Omitted and null fields both represent absence.
///
/// Use [Self::require] when acting on this identifier, or [Self::optional]
/// for relationships that may be omitted or explicitly empty.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReceivedId<T>(Option<WireId<T>>);

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum WireId<T> {
    Valid(T),
    Invalid(JsonValue),
}

impl<T> Default for ReceivedId<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> fmt::Debug for ReceivedId<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.0 {
            Some(WireId::Valid(_)) => "ReceivedId(valid)",
            Some(WireId::Invalid(_)) => "ReceivedId(invalid)",
            None => "ReceivedId(missing)",
        })
    }
}

impl<T> From<T> for ReceivedId<T> {
    fn from(id: T) -> Self {
        Self(Some(WireId::Valid(id)))
    }
}

impl<T> ReceivedId<T> {
    /// True for a missing or null field. An empty string is present.
    pub fn is_missing(&self) -> bool {
        self.0.is_none()
    }

    /// Original unrecognized value, including an explicitly empty string.
    pub fn invalid_value(&self) -> Option<&JsonValue> {
        match &self.0 {
            Some(WireId::Invalid(value)) => Some(value),
            _ => None,
        }
    }

    /// Borrow a valid identifier for matching. Missing and malformed values
    /// never match. Use [Self::require] to distinguish the failures.
    pub fn valid(&self) -> Option<&T> {
        match &self.0 {
            Some(WireId::Valid(id)) => Some(id),
            _ => None,
        }
    }

    /// Require a valid identifier without reparsing the wire value.
    pub fn require(&self) -> Result<&T, LarkError> {
        self.require_field("identifier")
    }

    /// Move out a valid identifier, preserving the distinction between a
    /// missing and an invalid field on failure.
    pub fn into_required(self) -> Result<T, LarkError> {
        match self.0 {
            Some(WireId::Valid(id)) => Ok(id),
            Some(WireId::Invalid(_)) => Err(LarkError::invalid_parameter("identifier")),
            None => Err(LarkError::missing_parameter("identifier")),
        }
    }

    pub(crate) fn response_field(
        &self,
        response: &crate::ApiResp,
        field: &'static str,
    ) -> Result<&T, LarkError> {
        match &self.0 {
            Some(WireId::Valid(id)) => Ok(id),
            Some(WireId::Invalid(_)) => {
                Err(response.invalid_field(field, crate::ResponseFieldFailure::Invalid))
            }
            None => Err(response.missing_field(field)),
        }
    }

    pub(crate) fn into_response_field(
        self,
        response: &crate::resp::ApiResp,
        field: &'static str,
    ) -> Result<T, LarkError> {
        match self.0 {
            Some(WireId::Valid(id)) => Ok(id),
            Some(WireId::Invalid(_)) => {
                Err(response.invalid_field(field, crate::error::ResponseFieldFailure::Invalid))
            }
            None => Err(response.missing_field(field)),
        }
    }

    /// Accept omitted and explicitly empty relationships. Reject malformed
    /// values, including nonempty whitespace.
    pub fn optional(&self) -> Result<Option<&T>, LarkError> {
        self.optional_field("identifier")
    }

    pub(crate) fn require_field(&self, field: &'static str) -> Result<&T, LarkError> {
        match &self.0 {
            Some(WireId::Valid(id)) => Ok(id),
            Some(WireId::Invalid(_)) => Err(LarkError::invalid_parameter(field)),
            None => Err(LarkError::missing_parameter(field)),
        }
    }

    pub(crate) fn optional_field(&self, field: &'static str) -> Result<Option<&T>, LarkError> {
        if self.is_missing()
            || self
                .invalid_value()
                .is_some_and(|value| value.as_str() == Some(""))
        {
            return Ok(None);
        }
        self.require_field(field).map(Some)
    }
}

/// A single person's independent identity fields, as used in event payloads.
/// Each field can be absent, malformed or valid independently of the others.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UserIdentity {
    /// Tenant-scoped user identifier.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub user_id: ReceivedId<UserId>,
    /// Application-scoped open identifier.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_id: ReceivedId<OpenId>,
    /// Developer-scoped union identifier.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub union_id: ReceivedId<UnionId>,
}

impl UserIdentity {
    /// Borrow the tenant-scoped identifier if valid.
    pub fn user_id(&self) -> Option<&UserId> {
        self.user_id.valid()
    }

    /// Borrow the application-scoped identifier if valid.
    pub fn open_id(&self) -> Option<&OpenId> {
        self.open_id.valid()
    }

    /// Borrow the developer-scoped identifier if valid.
    pub fn union_id(&self) -> Option<&UnionId> {
        self.union_id.valid()
    }
}

/// One explicitly selected kind of person identifier. A matching value of
/// another kind does not identify the same person.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PersonId {
    /// Identifier within an application.
    OpenId(OpenId),
    /// Identifier within a tenant.
    UserId(UserId),
    /// Identifier across a developer's apps.
    UnionId(UnionId),
}

impl PersonId {
    /// Borrow the unescaped identifier.
    pub fn as_str(&self) -> &str {
        match self {
            Self::OpenId(id) => id.as_str(),
            Self::UserId(id) => id.as_str(),
            Self::UnionId(id) => id.as_str(),
        }
    }

    /// Whether the corresponding, valid field of this identity matches.
    pub fn matches(&self, identity: &UserIdentity) -> bool {
        match self {
            Self::OpenId(id) => identity.open_id() == Some(id),
            Self::UserId(id) => identity.user_id() == Some(id),
            Self::UnionId(id) => identity.union_id() == Some(id),
        }
    }
}

/// Link between a topic reply and its synchronized copy in the chat.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SyncToChatInfo {
    /// Platform type distinguishing the reply from the chat copy.
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub type_: Option<i64>,
    /// Root thread of the topic reply.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub thread_id: ReceivedId<ThreadId>,
    /// ID of the corresponding message on the other side of the link.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub related_message_id: ReceivedId<MessageId>,
}

/// Checked identifiers for a selected event, historical message or receipt.
/// The incoming values remain available on the original payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MessageIds<'a> {
    message_id: &'a MessageId,
    chat_id: Option<&'a ChatId>,
    parent_id: Option<&'a MessageId>,
    root_id: Option<&'a MessageId>,
    thread_id: Option<&'a ThreadId>,
    upper_message_id: Option<&'a MessageId>,
    related_message_id: Option<&'a MessageId>,
    sync_thread_id: Option<&'a ThreadId>,
}

impl<'a> MessageIds<'a> {
    pub(crate) fn from_fields(
        message_id: &'a ReceivedId<MessageId>,
        chat_id: &'a ReceivedId<ChatId>,
        parent_id: &'a ReceivedId<MessageId>,
        root_id: &'a ReceivedId<MessageId>,
        thread_id: &'a ReceivedId<ThreadId>,
        upper_message_id: &'a ReceivedId<MessageId>,
        sync: Option<&'a SyncToChatInfo>,
    ) -> Result<Self, LarkError> {
        Ok(Self {
            message_id: message_id.require_field("message_id")?,
            chat_id: chat_id.optional_field("chat_id")?,
            parent_id: parent_id.optional_field("parent_id")?,
            root_id: root_id.optional_field("root_id")?,
            thread_id: thread_id.optional_field("thread_id")?,
            upper_message_id: upper_message_id.optional_field("upper_message_id")?,
            related_message_id: sync
                .map(|link| link.related_message_id.optional_field("related_message_id"))
                .transpose()?
                .flatten(),
            sync_thread_id: sync
                .map(|link| link.thread_id.optional_field("sync_to_chat_info.thread_id"))
                .transpose()?
                .flatten(),
        })
    }

    /// This message, suitable for a reply or lookup.
    pub fn message_id(&self) -> &'a MessageId {
        self.message_id
    }

    /// The conversation reported for this message.
    pub fn chat_id(&self) -> Option<&'a ChatId> {
        self.chat_id
    }

    /// The immediate parent, if supplied.
    pub fn parent_id(&self) -> Option<&'a MessageId> {
        self.parent_id
    }

    /// The root message, independent of the parent.
    pub fn root_id(&self) -> Option<&'a MessageId> {
        self.root_id
    }

    /// The actual thread ID. No fallback to a message ID is performed.
    pub fn thread_id(&self) -> Option<&'a ThreadId> {
        self.thread_id
    }

    /// The containing message in a merged forward.
    pub fn upper_message_id(&self) -> Option<&'a MessageId> {
        self.upper_message_id
    }

    /// The synchronized copy or original reported by the platform.
    pub fn related_message_id(&self) -> Option<&'a MessageId> {
        self.related_message_id
    }

    /// The synchronized message's topic, independent of this message's thread.
    pub fn sync_thread_id(&self) -> Option<&'a ThreadId> {
        self.sync_thread_id
    }
}
