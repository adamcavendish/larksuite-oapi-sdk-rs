use serde::{Deserialize, Serialize, Serializer};

use crate::id::{AppId, ChatId, OpenBotId, OpenId, UnionId, UserId};
use crate::{JsonValue, LarkError};

/// The identity carried by an incoming IM user, mention or bot. The wire
/// discriminator is authoritative even when the value resembles a different ID.
#[derive(Clone, PartialEq)]
#[non_exhaustive]
pub enum ActorId {
    /// An application-scoped user.
    OpenId(OpenId),
    /// A tenant-scoped user.
    UserId(UserId),
    /// A developer-scoped user.
    UnionId(UnionId),
    /// The application's ID.
    AppId(AppId),
    /// A bot's open identifier.
    OpenBotId(OpenBotId),
    /// An unrecognized or missing discriminator. The original fields remain
    /// available on the sender or mention.
    Unknown,
}

redacted_debug!(ActorId);

impl ActorId {
    pub(crate) fn from_wire(
        kind: Option<&JsonValue>,
        value: Option<&JsonValue>,
    ) -> Result<Option<Self>, LarkError> {
        Self::with_kind(kind.and_then(|kind| kind.as_str()), value)
    }

    pub(super) fn with_kind(
        kind: Option<&str>,
        value: Option<&JsonValue>,
    ) -> Result<Option<Self>, LarkError> {
        let Some(value) = value else {
            return Ok(None);
        };
        let text = || {
            value
                .as_str()
                .ok_or_else(|| LarkError::invalid_parameter("identity"))
        };
        Ok(Some(match kind {
            Some("open_id") => Self::OpenId(text()?.parse()?),
            Some("union_id") => Self::UnionId(text()?.parse()?),
            Some("user_id") => Self::UserId(text()?.parse()?),
            Some("app_id") => Self::AppId(text()?.parse()?),
            Some("open_bot_id") => Self::OpenBotId(text()?.parse()?),
            _ => Self::Unknown,
        }))
    }
}

/// A message recipient. Choosing the variant sets both the JSON value and
/// the `receive_id_type` query parameter. Email is always explicit.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Recipient {
    /// A direct or group chat.
    Chat(ChatId),
    /// A person in this application.
    OpenId(OpenId),
    /// A person in this tenant.
    UserId(UserId),
    /// A person across applications belonging to the same developer.
    UnionId(UnionId),
    /// A nonblank email address. The platform verifies delivery eligibility.
    Email(String),
}

redacted_debug!(Recipient);

impl Recipient {
    /// The raw address carried in the message body.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Chat(id) => id.as_str(),
            Self::OpenId(id) => id.as_str(),
            Self::UserId(id) => id.as_str(),
            Self::UnionId(id) => id.as_str(),
            Self::Email(address) => address,
        }
    }

    /// The exact discriminator paired with the address.
    pub fn receive_id_type(&self) -> &'static str {
        match self {
            Self::Chat(_) => "chat_id",
            Self::OpenId(_) => "open_id",
            Self::UserId(_) => "user_id",
            Self::UnionId(_) => "union_id",
            Self::Email(_) => "email",
        }
    }

    pub(crate) fn validate(&self) -> Result<(), LarkError> {
        if let Self::Email(address) = self
            && (address.contains(char::is_whitespace)
                || !address.split_once('@').is_some_and(|(local, domain)| {
                    !local.is_empty() && !domain.is_empty() && !domain.contains('@')
                }))
        {
            return Err(LarkError::invalid_parameter("email"));
        }
        Ok(())
    }

    pub(super) fn serialize_id<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// The identifier namespace requested for user fields in an IM response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum UserIdType {
    /// Application-scoped user IDs.
    OpenId,
    /// Tenant-scoped user IDs.
    UserId,
    /// Developer-scoped user IDs.
    UnionId,
}

impl UserIdType {
    /// The platform's wire discriminator.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenId => "open_id",
            Self::UserId => "user_id",
            Self::UnionId => "union_id",
        }
    }
}

/// A group of users in one namespace. The discriminator applies to the
/// whole request, so mixed kinds cannot be serialized as a single list.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum UserIds<'a> {
    /// Application-scoped users.
    OpenId(&'a [OpenId]),
    /// Tenant-scoped users.
    UserId(&'a [UserId]),
    /// Developer-scoped users.
    UnionId(&'a [UnionId]),
}

impl UserIds<'_> {
    /// The namespace of every identifier in this list.
    pub fn kind(self) -> UserIdType {
        match self {
            Self::OpenId(_) => UserIdType::OpenId,
            Self::UserId(_) => UserIdType::UserId,
            Self::UnionId(_) => UserIdType::UnionId,
        }
    }

    pub(crate) fn len(self) -> usize {
        match self {
            Self::OpenId(ids) => ids.len(),
            Self::UserId(ids) => ids.len(),
            Self::UnionId(ids) => ids.len(),
        }
    }

    pub(crate) fn any(self, mut predicate: impl FnMut(&str) -> bool) -> bool {
        match self {
            Self::OpenId(ids) => ids.iter().any(|id| predicate(id.as_str())),
            Self::UserId(ids) => ids.iter().any(|id| predicate(id.as_str())),
            Self::UnionId(ids) => ids.iter().any(|id| predicate(id.as_str())),
        }
    }
}

pub(crate) fn user_id_type<'a>(
    explicit: Option<UserIdType>,
    lists: impl IntoIterator<Item = UserIds<'a>>,
) -> Result<Option<&'static str>, LarkError> {
    let mut selected = explicit;
    for list in lists {
        if list.len() == 0 {
            return Err(LarkError::missing_parameter("user_ids"));
        }
        if selected.is_some_and(|kind| list.kind() != kind) {
            return Err(LarkError::conflict("user_id_type", "conflicting user IDs"));
        }
        selected = Some(list.kind());
    }
    // Preserve the endpoint's default when the caller did not opt in.
    Ok(selected
        .filter(|kind| explicit.is_some() || *kind != UserIdType::OpenId)
        .map(UserIdType::as_str))
}
