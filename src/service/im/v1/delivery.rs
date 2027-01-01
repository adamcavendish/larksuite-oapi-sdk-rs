//! One message submission. A reply always targets the selected message.

mod content;
mod receipt;

use std::borrow::Cow;
use std::io;

use serde::{Deserialize, Serialize};

use super::{MessageSendMode, MessageType, Recipient};
use crate::LarkError;
use crate::id::{ChatId, MessageId, ThreadId};

pub use content::{
    EditableContent, MentionTarget, OutboundContent, PostBody, PostElement, RichPost,
};
pub use receipt::MessageReceipt;

/// A forwarding destination. Only the three forwarding operations can
/// address a topic directly by its thread ID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ForwardTarget<'a> {
    /// Forward to a person or a chat.
    Recipient(&'a Recipient),
    /// Forward to an existing topic.
    Thread(&'a ThreadId),
}

impl<'a> ForwardTarget<'a> {
    pub(super) fn address(self) -> Result<(&'static str, &'a str), LarkError> {
        match self {
            Self::Recipient(recipient) => {
                recipient.validate()?;
                Ok((recipient.receive_id_type(), recipient.as_str()))
            }
            Self::Thread(thread) => Ok(("thread_id", thread.as_str())),
        }
    }
}

/// How to set `reply_in_thread`. Only the receipt tells you the actual thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ReplyMode {
    /// Omit the field and let the service apply its default.
    PlatformDefault,
    /// Request an ordinary reply explicitly.
    Normal,
    /// Request a reply in a topic.
    InThread,
}

impl ReplyMode {
    fn wire(self) -> Option<bool> {
        match self {
            Self::PlatformDefault => None,
            Self::Normal => Some(false),
            Self::InThread => Some(true),
        }
    }
}

/// A new message has a recipient. A reply has a parent message, never a thread ID.
///
/// ```compile_fail
/// use larksuite_oapi_sdk_rs::{id::ThreadId, service::im::v1::Destination};
/// let thread: ThreadId = "omt_thread".parse().unwrap();
/// let destination = Destination::reply_in_thread(&thread);
/// ```
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "target", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Destination {
    /// Deliver a new message to this exact recipient.
    Create(Recipient),
    /// Reply to the specified message without redirecting to its chat.
    Reply {
        /// The message to address in the reply URL.
        message_id: MessageId,
        /// Whether to send an explicit thread flag.
        mode: ReplyMode,
    },
}

redacted_debug!(Destination);

impl Destination {
    /// Reply without setting `reply_in_thread`.
    pub fn reply(message_id: &MessageId) -> Self {
        Self::Reply {
            message_id: message_id.clone(),
            mode: ReplyMode::PlatformDefault,
        }
    }

    /// Reply with `reply_in_thread` set to false.
    pub fn reply_normally(message_id: &MessageId) -> Self {
        Self::Reply {
            message_id: message_id.clone(),
            mode: ReplyMode::Normal,
        }
    }

    /// Reply with `reply_in_thread` set to true.
    pub fn reply_in_thread(message_id: &MessageId) -> Self {
        Self::Reply {
            message_id: message_id.clone(),
            mode: ReplyMode::InThread,
        }
    }
}

/// A single, repeatable message request. Uploads, splitting and decisions
/// to use a different destination are separate operations.
#[derive(Clone)]
#[must_use]
pub struct SendMessage {
    destination: Destination,
    content: OutboundContent,
    uuid: Option<String>,
    expected_chat: Option<ChatId>,
    expected_root: Option<MessageId>,
}

redacted_debug!(SendMessage);

impl SendMessage {
    /// Prepare a single submission with no implicit UUID or expectations.
    pub fn new(destination: Destination, content: OutboundContent) -> Self {
        Self {
            destination,
            content,
            uuid: None,
            expected_chat: None,
            expected_root: None,
        }
    }

    /// Set the platform deduplication key (up to 50 characters). Omit for one
    /// submission. Keep the same destination and content when reusing a key.
    pub fn uuid(mut self, key: impl Into<String>) -> Self {
        self.uuid = Some(key.into());
        self
    }

    /// Require the receipt to identify this chat. An omitted chat fails this check.
    pub fn expect_chat(mut self, chat: &ChatId) -> Self {
        self.expected_chat = Some(chat.clone());
        self
    }

    /// Require a particular root, independently of the reply target.
    pub fn expect_root(mut self, root: &MessageId) -> Self {
        self.expected_root = Some(root.clone());
        self
    }

    /// The exact destination the SDK will use for this request.
    pub fn destination(&self) -> &Destination {
        &self.destination
    }

    /// The key as supplied by the caller. The SDK never generates one for a single send.
    pub fn key(&self) -> Option<&str> {
        self.uuid.as_deref()
    }

    #[cfg(feature = "messaging")]
    pub(crate) fn validate_size(&self, mode: Option<MessageSendMode>) -> Result<(), LarkError> {
        self.payload(mode)?.check_size()
    }

    /// Number of bytes in the outbound JSON body including the escaped content.
    /// Pass the same mode as for the IM resource. Server-side expansion of
    /// templates and styles can still make an otherwise valid request too large.
    pub fn encoded_len(&self, mode: Option<MessageSendMode>) -> Result<usize, LarkError> {
        body_len(&self.payload(mode)?)
    }

    // The first receipt chooses the reply URL. Its message ID never
    // appears in the reply body, so the full body can be sized up front.
    #[cfg(feature = "messaging")]
    pub(crate) fn planned_len(
        &self,
        mode: Option<MessageSendMode>,
        reply_to_first: bool,
    ) -> Result<(usize, usize), LarkError> {
        let mut payload = self.payload(mode)?;
        if reply_to_first {
            payload.receive_id = None;
            payload.reply_in_thread = Some(true);
        }
        Ok((body_len(&payload)?, request_limit(payload.msg_type)))
    }

    pub(super) fn payload(
        &self,
        send_mode: Option<MessageSendMode>,
    ) -> Result<Payload<'_>, LarkError> {
        crate::transport::validate_message_key(self.key())?;
        let (receive_id, reply_in_thread) = match &self.destination {
            Destination::Create(recipient) => {
                recipient.validate()?;
                if let Recipient::Chat(chat) = recipient
                    && self.expected_chat.as_ref().is_some_and(|id| id != chat)
                {
                    return Err(LarkError::conflict(
                        "expected_chat",
                        "expected chat must match the recipient",
                    ));
                }
                (Some(recipient.as_str()), None)
            }
            Destination::Reply { mode, .. } => (None, mode.wire()),
        };
        let (msg_type, content) = self.content.encode()?;
        Ok(Payload {
            receive_id,
            reply_in_thread,
            msg_type,
            content,
            uuid: self.key(),
            send_mode,
        })
    }
}

#[derive(Serialize)]
pub(super) struct Payload<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    receive_id: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_in_thread: Option<bool>,
    msg_type: &'static str,
    content: Cow<'a, str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    uuid: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    send_mode: Option<MessageSendMode>,
}

impl Payload<'_> {
    pub(super) fn check_size(&self) -> Result<(), LarkError> {
        check_size(self.msg_type, self)
    }
}

#[derive(Serialize)]
pub(super) struct Edit {
    msg_type: &'static str,
    content: String,
}

#[cfg(feature = "messaging")]
impl EditableContent {
    /// Remaining bytes for the escaped text after accounting for the PUT envelope.
    pub(crate) fn text_edit_budget() -> Result<usize, LarkError> {
        // A single ASCII letter contributes one byte through both JSON layers.
        let sample = Edit::new(&Self::Text("x".to_owned()))?;
        Ok(request_limit(MessageType::TEXT) - (body_len(&sample)? - 1))
    }
}

impl Edit {
    pub(super) fn new(content: &EditableContent) -> Result<Self, LarkError> {
        let (msg_type, content) = content.encode()?;
        let payload = Self { msg_type, content };
        check_size(msg_type, &payload)?;
        Ok(payload)
    }
}

#[derive(Serialize)]
pub(super) struct Patch {
    content: String,
}

impl Patch {
    pub(super) fn new(card: &impl crate::card::PatchableCard) -> Result<Self, LarkError> {
        let payload = Self {
            content: card.patch_content()?,
        };
        check_size(MessageType::INTERACTIVE, &payload)?;
        Ok(payload)
    }
}

// Count the actual JSON encoding without retaining a second copy of the body.
fn body_len(value: &impl Serialize) -> Result<usize, LarkError> {
    struct Count(usize);

    impl io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut count = Count(0);
    serde_json::to_writer(&mut count, value).map_err(LarkError::json_encode)?;
    Ok(count.0)
}

fn request_limit(kind: &str) -> usize {
    match kind {
        MessageType::TEXT => 150 * 1024,
        MessageType::POST | MessageType::INTERACTIVE => 30 * 1024,
        _ => usize::MAX,
    }
}

fn check_size(kind: &str, value: &impl Serialize) -> Result<(), LarkError> {
    let limit = request_limit(kind);
    if limit != usize::MAX && body_len(value)? > limit {
        return Err(LarkError::out_of_range(
            "content",
            format!("encoded request exceeds {limit} bytes"),
        ));
    }
    Ok(())
}
