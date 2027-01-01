//! Decode received message bodies without fetching related messages or resources.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::{Attachment, Message};
use crate::events::im;
use crate::id::{ChatId, MessageId, MessageIds, OpenId};
use crate::{JsonError, JsonValue, LarkError};

mod budget;
mod card;
mod decode;
mod post;
mod render;

pub use render::{RenderStyle, RenderedText};

/// A string field in a received message. Invalid values are retained so that
/// one incompatible message does not prevent retrieval of a history page.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MessageField(Option<JsonValue>);

redacted_debug!(MessageField);

impl MessageField {
    /// Borrow the exact string, including an explicitly empty string.
    pub fn as_str(&self) -> Option<&str> {
        self.0.as_ref()?.as_str()
    }

    /// Whether the service omitted the field or sent null.
    pub fn is_missing(&self) -> bool {
        self.0.is_none()
    }

    /// Inspect an incompatible wire value. The value may be private.
    pub fn invalid_value(&self) -> Option<&JsonValue> {
        self.0.as_ref().filter(|value| !value.is_string())
    }

    fn checked(&self, field: &'static str) -> Result<Option<&str>, MessageContentError> {
        if self.invalid_value().is_some() {
            return Err(MessageContentError::WrongType(field));
        }
        Ok(self.as_str())
    }
}

impl From<String> for MessageField {
    fn from(value: String) -> Self {
        Self(Some(serde_json::Value::String(value).into()))
    }
}

impl From<&str> for MessageField {
    fn from(value: &str) -> Self {
        value.to_owned().into()
    }
}

/// A REST message body. The embedded string is parsed only on explicit request.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MessageBody(JsonValue);

redacted_debug!(MessageBody);

impl MessageBody {
    /// Borrow the encoded content, without decoding or copying it.
    pub fn content(&self) -> Option<&str> {
        self.0.get("content")?.as_str()
    }

    /// Inspect the original body, including an incompatible wire shape.
    pub fn raw(&self) -> &JsonValue {
        &self.0
    }

    fn checked(&self) -> Result<Option<&str>, MessageContentError> {
        if !self.0.is_object() {
            return Err(MessageContentError::WrongType("body"));
        }
        match self.0.get("content") {
            Some(value) if !value.is_null() && !value.is_string() => {
                Err(MessageContentError::WrongType("content"))
            }
            _ => Ok(self.content()),
        }
    }
}

/// Which bound prevented a complete decode. The original message remains available.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum ContentLimit {
    /// Aggregate length of the outer body, mention metadata and reparsed JSON strings.
    InputBytes,
    /// JSON values, object keys and generated elements or table lookups.
    Nodes,
    /// Container depth within a JSON document.
    Depth,
    /// Number of JSON strings decoded inside the outer document.
    NestedJson,
    /// Total text and resource bytes retained in the extracted parts.
    ExpandedBytes,
    /// Total input items for merged forward expansion, including the root.
    ForwardItems,
}

/// A local message decode failure. Diagnostics never include message text or resource IDs.
#[derive(Clone, Debug, Eq, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum MessageContentError {
    /// A required field is absent or null.
    #[error("missing message field {0}")]
    Missing(&'static str),
    /// A field has the wrong JSON type.
    #[error("unexpected type for message field {0}")]
    WrongType(&'static str),
    /// A value is outside the accepted range or has invalid syntax.
    #[error("invalid message field {0}")]
    Invalid(&'static str),
    /// An outer body or nested JSON string could not be decoded.
    #[error("invalid JSON in message field {field}: {source}")]
    Json {
        /// SDK-defined field name.
        field: &'static str,
        /// Parser category without original content or positions.
        source: JsonError,
    },
    /// The requested limits do not allow a complete decode.
    #[error("message content limit exceeded ({0:?})")]
    Limit(ContentLimit),
}

/// Local bounds for a single message. No option triggers network access.
#[derive(Clone, Debug)]
#[must_use]
pub struct DecodeOptions {
    locale: Option<String>,
    input_bytes: usize,
    expanded_bytes: usize,
    nodes: usize,
    depth: usize,
    nested_json: usize,
    text_bytes: usize,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self {
            locale: None,
            input_bytes: 1024 * 1024,
            expanded_bytes: 1024 * 1024,
            nodes: 32_768,
            depth: 48,
            nested_json: 16,
            text_bytes: 64 * 1024,
        }
    }
}

impl DecodeOptions {
    // A tree of forwarded messages shares a decreasing text budget. Keep
    // the caller's per-message limit when it is smaller than the remainder.
    pub(super) fn cap_text_bytes(&mut self, remaining: usize) {
        self.text_bytes = self.text_bytes.min(remaining);
    }

    /// Prefer one locale. Fallback order is zh_cn, en_us, ja_jp, then lexical order.
    pub fn locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = Some(locale.into());
        self
    }

    /// Aggregate JSON input and mention keys and names. Default 1 MiB.
    pub fn max_input_bytes(mut self, bytes: usize) -> Self {
        self.input_bytes = bytes;
        self
    }

    /// Maximum retained part payloads, including repeated references. Default 1 MiB.
    pub fn max_expanded_bytes(mut self, bytes: usize) -> Self {
        self.expanded_bytes = bytes;
        self
    }

    /// Limit JSON nodes, object keys, emitted parts and table lookups. Default 32,768.
    pub fn max_nodes(mut self, count: usize) -> Self {
        self.nodes = count;
        self
    }

    /// Bound the depth of JSON containers. Default 48, hard maximum 64.
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.depth = depth.min(64);
        self
    }

    /// Bound the number of JSON strings reparsed within one message. Default 16.
    pub fn max_nested_json(mut self, count: usize) -> Self {
        self.nested_json = count;
        self
    }

    /// Bound the default plain text preview including separators and ellipsis.
    /// Default 64 KiB. Parts, mentions and resources remain complete.
    pub fn max_text_bytes(mut self, bytes: usize) -> Self {
        self.text_bytes = bytes;
        self
    }
}

/// Recognized structure of a received card. This is not a validated outbound card.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum CardFormat {
    /// The default receive shape with a title and rows of elements.
    Simplified,
    /// A Card JSON 1.0 document.
    V1,
    /// A Card JSON 2.0 document.
    V2,
    /// A future schema. Only the original message is available.
    Unknown,
}

/// Received content classification, separate from the outbound message API.
#[derive(Clone, Eq, PartialEq)]
#[non_exhaustive]
pub enum ContentKind {
    /// Plain message text.
    Text,
    /// A rich text document.
    Post,
    /// An image.
    Image,
    /// A file.
    File,
    /// A sound recording.
    Audio,
    /// A video, possibly with a separate image cover.
    Video,
    /// A sticker.
    Sticker,
    /// A shared chat.
    ShareChat(ChatId),
    /// A shared contact. The wire `user_id` here contains an open ID.
    ShareUser(OpenId),
    /// A received message card.
    Interactive {
        /// Shape of the contained card.
        format: CardFormat,
        /// Whether the card was returned inside `json_card`.
        wrapped: bool,
    },
    /// A marker for a merged forward. Children require a separate read.
    MergeForward,
    /// A folder reference. This is not a downloadable message file.
    Folder {
        /// Server-provided folder key.
        key: String,
        /// Optional display name.
        name: Option<String>,
    },
    /// A red packet with optional greeting text.
    RedPacket,
    /// A location with optional textual coordinates.
    Location {
        /// Unverified wire latitude.
        latitude: Option<String>,
        /// Unverified wire longitude.
        longitude: Option<String>,
    },
    /// A system notification.
    System,
    /// A poll with its question and options in display order.
    Vote,
    /// A meeting notification.
    VideoChat {
        /// Start time in Unix milliseconds.
        start_time_ms: Option<i64>,
    },
    /// A calendar invitation, share or change. The wire type identifies the operation.
    Calendar {
        /// Start time in Unix milliseconds.
        start_time_ms: Option<i64>,
        /// End time in Unix milliseconds.
        end_time_ms: Option<i64>,
    },
    /// A task with a rich text summary.
    Todo {
        /// Due time in Unix milliseconds.
        due_time_ms: Option<i64>,
    },
    /// The service marked the message deleted. Its body is not interpreted.
    Deleted,
    /// An unrecognized message type. The raw content remains available.
    Unknown,
}

redacted_debug!(ContentKind);

/// A reference in visible message content. Match its key against the original
/// message's mention records before using a person's identity.
#[derive(Clone, Eq, PartialEq)]
#[non_exhaustive]
pub struct ContentMention {
    /// Placeholder, mention token or explicit inline identifier as received.
    pub key: String,
    /// Optional display text. Never use this to authorize a sender.
    pub name: Option<String>,
}

redacted_debug!(ContentMention);

/// One visible part in document order. Metadata and hidden action values
/// are never interpreted as visible text.
#[derive(Clone, Eq, PartialEq)]
#[non_exhaustive]
pub enum ContentPart {
    /// A document or section title.
    Title(String),
    /// A run of visible text.
    Text(String),
    /// A line or paragraph break.
    Break,
    /// A horizontal divider.
    Divider,
    /// A link with an untrusted destination.
    Link {
        /// Display label.
        text: String,
        /// Unverified address, never fetched by the decoder.
        href: String,
    },
    /// Literal code with no mention or attachment expansion.
    Code {
        /// Optional language supplied by the author.
        language: Option<String>,
        /// Verbatim code.
        text: String,
    },
    /// An inline mention.
    Mention(ContentMention),
    /// A message resource. Reading it requires an explicit request.
    Attachment(Attachment),
    /// An unrecognized tag. Refer to the original content for all its fields.
    Unknown(String),
}

redacted_debug!(ContentPart);

/// An inbound-only view with a borrowed raw string and owned decoded parts.
#[derive(Clone, PartialEq, Eq)]
pub struct DecodedContent<'a> {
    message_type: Option<&'a str>,
    raw: Option<&'a str>,
    kind: ContentKind,
    locale: Option<String>,
    parts: Vec<ContentPart>,
    text: RenderedText,
}

impl fmt::Debug for DecodedContent<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("DecodedContent")
            .finish_non_exhaustive()
    }
}

impl<'a> DecodedContent<'a> {
    pub(crate) fn from_event_fields(
        message_type: &'a str,
        content: &'a MessageField,
        options: &DecodeOptions,
        mentions: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, LarkError> {
        Ok(decode::content(
            Some(message_type),
            content.checked("content")?,
            false,
            options,
            mentions,
        )?)
    }

    /// Decode one encoded body without a message ID or mention list.
    pub fn decode(message_type: &'a str, raw: &'a str) -> Result<Self, LarkError> {
        Self::decode_with(message_type, raw, &DecodeOptions::default())
    }

    /// Decode a body with an explicit locale and resource bounds.
    pub fn decode_with(
        message_type: &'a str,
        raw: &'a str,
        options: &DecodeOptions,
    ) -> Result<Self, LarkError> {
        Ok(decode::content(
            Some(message_type),
            Some(raw),
            false,
            options,
            std::iter::empty(),
        )?)
    }

    /// Original type, including a future platform type.
    pub fn message_type(&self) -> Option<&'a str> {
        self.message_type
    }

    /// Original embedded string. It can contain private fields.
    pub fn raw(&self) -> Option<&'a str> {
        self.raw
    }

    /// Inbound content classification.
    pub fn kind(&self) -> &ContentKind {
        &self.kind
    }

    /// First locale selected from a localized document or field.
    pub fn locale(&self) -> Option<&str> {
        self.locale.as_deref()
    }

    /// Structured parts in display order, including unknown tags.
    pub fn parts(&self) -> &[ContentPart] {
        &self.parts
    }

    /// Plain preview with no synthetic attachment or unsupported-message labels.
    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    /// Take the bounded preview and its truncation status without copying the text.
    pub fn into_text(self) -> RenderedText {
        self.text
    }

    /// Whether the plain preview omitted anything because of the text byte limit.
    pub fn is_truncated(&self) -> bool {
        self.text.is_truncated()
    }

    /// Format a new preview from the original decoded parts, including optional
    /// Markdown conventions. The result is untrusted application text.
    pub fn render(&self, style: RenderStyle, max_bytes: usize) -> RenderedText {
        render::render(&self.kind, &self.parts, style, max_bytes)
    }

    /// Iterate referenced resources in document order, without downloading them.
    pub fn attachments(&self) -> impl Iterator<Item = &Attachment> {
        self.parts.iter().filter_map(|part| match part {
            ContentPart::Attachment(value) => Some(value),
            _ => None,
        })
    }

    /// Iterate visible references, including repeated occurrences.
    pub fn mentions(&self) -> impl Iterator<Item = &ContentMention> {
        self.parts.iter().filter_map(|part| match part {
            ContentPart::Mention(value) => Some(value),
            _ => None,
        })
    }
}

/// A checked message identity and decoded content. The original message retains
/// the sender, timestamps, raw mentions and any unrecognized fields it modeled.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedMessage<'a> {
    ids: MessageIds<'a>,
    content: DecodedContent<'a>,
}

impl<'a> DecodedMessage<'a> {
    /// The triggering message, never substituted with its parent or root.
    pub fn message_id(&self) -> &'a MessageId {
        self.ids.message_id()
    }

    /// Check chat, thread, parent, root and forwarding relationships independently.
    pub fn identifiers(&self) -> MessageIds<'a> {
        self.ids
    }

    /// Read the decoded content without fetching other messages.
    pub fn content(&self) -> &DecodedContent<'a> {
        &self.content
    }
}

impl Message {
    /// Decode one REST result. Other messages in the same page remain independent.
    pub fn decode(&self) -> Result<DecodedMessage<'_>, LarkError> {
        self.decode_with(&DecodeOptions::default())
    }

    /// Decode a REST message with a preferred locale and explicit limits.
    pub fn decode_with(&self, options: &DecodeOptions) -> Result<DecodedMessage<'_>, LarkError> {
        Ok(DecodedMessage {
            ids: self.identifiers()?,
            content: self.decode_content(options)?,
        })
    }

    /// Read the body without requiring a usable ID.
    pub fn decode_content(&self, options: &DecodeOptions) -> Result<DecodedContent<'_>, LarkError> {
        let deleted = self.deleted == Some(true);
        let (kind, raw) = if deleted {
            (
                self.msg_type.as_str(),
                self.body.as_ref().and_then(MessageBody::content),
            )
        } else {
            (
                self.msg_type.checked("msg_type")?,
                self.body
                    .as_ref()
                    .map(MessageBody::checked)
                    .transpose()?
                    .flatten(),
            )
        };
        let mentions = self.mentions.iter().flatten().filter_map(|mention| {
            Some((
                mention.key.as_deref()?,
                mention.name.as_deref().unwrap_or_default(),
            ))
        });
        Ok(decode::content(kind, raw, deleted, options, mentions)?)
    }
}

impl im::Message {
    /// Decode a receive event using the same reader as REST history.
    pub fn decode(&self) -> Result<DecodedMessage<'_>, LarkError> {
        self.decode_with(&DecodeOptions::default())
    }

    /// Decode a receive event with a preferred locale and explicit limits.
    pub fn decode_with(&self, options: &DecodeOptions) -> Result<DecodedMessage<'_>, LarkError> {
        Ok(DecodedMessage {
            ids: self.identifiers()?,
            content: self.decode_content(options)?,
        })
    }

    /// Read the body without requiring a usable ID.
    pub fn decode_content(&self, options: &DecodeOptions) -> Result<DecodedContent<'_>, LarkError> {
        let mentions = self
            .mentions
            .iter()
            .map(|mention| (mention.key.as_str(), mention.name.as_str()));
        DecodedContent::from_event_fields(&self.message_type, &self.content, options, mentions)
    }
}
