use std::ops::Range;

use uuid::Uuid;

use crate::LarkError;
use crate::id::{ChatId, MessageId};
use crate::service::im::{
    Destination, MentionTarget, MessageSendMode, OutboundContent, PostBody, PostElement, Recipient,
    RichPost, SendMessage,
};

use super::delivery::Delivery;
use super::split::Splitter;

const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;
const MAX_REQUEST_BYTES: usize = 16 * 1024 * 1024;
const MAX_PARTS: usize = 1024;

/// Plan an ordered text or Markdown delivery without performing I/O.
///
/// The input is borrowed only while preparing the delivery. Each part gets
/// a distinct key. Keep the returned [Delivery] for retries and reconciliation.
/// A delivery accepts at most 4 MiB of input and 16 MiB of encoded request bodies.
#[must_use]
pub struct LongMessage<'a> {
    source: &'a str,
    format: Format,
    mentions: Vec<MentionTarget>,
    escape: bool,
    mode: Option<MessageSendMode>,
    key: Option<String>,
    max_bytes: usize,
    max_request_bytes: usize,
    max_parts: usize,
}

enum Format {
    Text,
    Markdown { locale: String, title: String },
}

impl<'a> LongMessage<'a> {
    /// Send text verbatim. The platform can interpret markup such as mentions.
    pub fn text(text: &'a str) -> Self {
        Self {
            source: text,
            format: Format::Text,
            mentions: Vec::new(),
            escape: false,
            mode: None,
            key: None,
            max_bytes: usize::MAX,
            max_request_bytes: usize::MAX,
            max_parts: MAX_PARTS,
        }
    }

    /// Send raw Markdown in a `zh_cn` post with an empty title.
    pub fn markdown(markdown: &'a str) -> Self {
        Self::markdown_post("zh_cn", "", markdown)
    }

    /// Send raw Markdown in the given language. Only the first part carries
    /// the visible title. All parts use the same language and the `md` tag.
    pub fn markdown_post(
        locale: impl Into<String>,
        title: impl Into<String>,
        markdown: &'a str,
    ) -> Self {
        Self {
            format: Format::Markdown {
                locale: locale.into(),
                title: title.into(),
            },
            ..Self::text(markdown)
        }
    }

    /// Escape literal `<` as `&lt;` to prevent literal platform tags in the
    /// body. Preserve fenced code and paired inline code on a single Markdown
    /// line. Links and other formatting remain active. This is not a general
    /// Markdown sanitizer.
    pub fn escape_tags(mut self) -> Self {
        self.escape = true;
        self
    }

    /// Add a mention to the first part. Posts use a separate, structured
    /// paragraph. Text uses the platform's tag with an empty display label.
    pub fn mention(mut self, target: MentionTarget) -> Self {
        self.mentions.push(target);
        self
    }

    /// Use this stable key for part one and append `-2`, `-3`, ... to it
    /// for subsequent parts. Every key must fit in 50 characters. If omitted,
    /// preparation generates a single random UUID for the first part.
    pub fn uuid(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Set the same sending mode for all parts. Requires a user access token.
    pub fn send_mode(mut self, mode: MessageSendMode) -> Self {
        self.mode = Some(mode);
        self
    }

    /// Limit each rendered text or Markdown fragment in UTF-8 bytes, including
    /// escaped tags and any inserted fence delimiters. The title, mentions and
    /// JSON wrapper count toward [Self::max_request_bytes] separately.
    pub fn max_bytes(mut self, limit: usize) -> Self {
        self.max_bytes = limit;
        self
    }

    /// Further restrict the complete encoded JSON request body. The platform
    /// limits (150 KiB for text, 30 KiB for posts) always apply.
    pub fn max_request_bytes(mut self, limit: usize) -> Self {
        self.max_request_bytes = limit;
        self
    }

    /// Limit the number of parts. The default and upper bound are 1024.
    pub fn max_parts(mut self, limit: usize) -> Self {
        self.max_parts = limit;
        self
    }

    /// Submit every part to the same recipient or reply target. Preparation
    /// performs no I/O and rejects any invalid part before the first send.
    pub fn prepare(self, destination: Destination) -> Result<Delivery, LarkError> {
        self.plan(destination, false)
    }

    /// Explicitly create the first message in a chat and send the rest as
    /// topic replies to its confirmed message ID. The SDK never switches
    /// back to the chat after a failed reply.
    pub fn start_thread(self, chat: &ChatId) -> Result<Delivery, LarkError> {
        self.plan(Destination::Create(Recipient::Chat(chat.clone())), true)
    }

    fn plan(self, destination: Destination, start_thread: bool) -> Result<Delivery, LarkError> {
        if self.source.is_empty() {
            return Err(LarkError::missing_parameter("content"));
        }
        if self.source.len() > MAX_INPUT_BYTES {
            return Err(LarkError::out_of_range("content", "input exceeds 4 MiB"));
        }
        if !(1..=MAX_PARTS).contains(&self.max_parts) {
            return Err(LarkError::out_of_range(
                "max_parts",
                "expected 1 to 1024 parts",
            ));
        }
        let base = self.key.unwrap_or_else(|| Uuid::new_v4().to_string());
        crate::transport::validate_message_key(Some(&base))?;
        let markdown = matches!(self.format, Format::Markdown { .. });
        let layout = Layout {
            destination,
            start_thread,
            format: self.format,
            mentions: self.mentions,
            mode: self.mode,
        };
        let mut splitter = Splitter::new(self.source, markdown, self.escape);
        let mut parts = Vec::new();
        let mut total = 0;
        while !splitter.finished() {
            if parts.len() == self.max_parts {
                return Err(LarkError::out_of_range(
                    "max_parts",
                    "delivery requires more parts",
                ));
            }
            let first = parts.is_empty();
            let key = if first {
                base.clone()
            } else {
                format!("{base}-{}", parts.len() + 1)
            };
            let reply = start_thread && !first;
            // A single ASCII letter contributes one byte at both JSON layers.
            // Measure the rest with the IM encoder, including the actual key.
            let (sample, limit) = layout
                .request("x", &key, first, None)?
                .planned_len(layout.mode, reply)?;
            let limit = limit.min(self.max_request_bytes);
            let available = limit.checked_sub(sample - 1).ok_or_else(too_small)?;
            let piece = splitter.take(self.max_bytes, available)?;
            let (encoded_len, _) = layout
                .request(&piece.text, &key, first, None)?
                .planned_len(layout.mode, reply)?;
            if encoded_len > limit {
                return Err(too_small());
            }
            total += encoded_len;
            if total > MAX_REQUEST_BYTES {
                return Err(LarkError::out_of_range(
                    "content",
                    "encoded delivery exceeds 16 MiB",
                ));
            }
            parts.push(MessagePart {
                key,
                text: piece.text,
                range: piece.range,
                prefix: piece.prefix,
                suffix: piece.suffix,
                encoded_len,
            });
        }
        Ok(Delivery::new(layout, parts))
    }
}

pub(super) fn too_small() -> LarkError {
    LarkError::out_of_range(
        "max_request_bytes",
        "the encoded request cannot fit the next unit",
    )
}

pub(super) struct Layout {
    pub(super) destination: Destination,
    pub(super) start_thread: bool,
    pub(super) mode: Option<MessageSendMode>,
    format: Format,
    mentions: Vec<MentionTarget>,
}

impl Layout {
    pub(super) fn request(
        &self,
        text: &str,
        key: &str,
        first: bool,
        root: Option<&MessageId>,
    ) -> Result<SendMessage, LarkError> {
        let mentions = if first { self.mentions.as_slice() } else { &[] };
        let content = match &self.format {
            Format::Text => {
                OutboundContent::text_with_mentions(text, mentions.iter().map(|id| (id, "")))?
            }
            Format::Markdown { locale, title } => {
                let mut body = PostBody::new(if first { title.as_str() } else { "" });
                if !mentions.is_empty() {
                    body = body.paragraph(
                        mentions
                            .iter()
                            .cloned()
                            .map(|user_id| PostElement::Mention { user_id }),
                    );
                }
                OutboundContent::post(RichPost::new(locale, body.markdown(text)))
            }
        };
        let destination = root
            .map(Destination::reply_in_thread)
            .unwrap_or_else(|| self.destination.clone());
        let mut request = SendMessage::new(destination, content).uuid(key);
        if let Some(root) = root {
            request = request.expect_root(root);
        }
        if self.start_thread
            && let Destination::Create(Recipient::Chat(chat)) = &self.destination
        {
            request = request.expect_chat(chat);
        }
        Ok(request)
    }
}

/// An immutable, preflighted fragment. Debug omits content and keys.
pub struct MessagePart {
    key: String,
    text: String,
    range: Range<usize>,
    prefix: usize,
    suffix: usize,
    encoded_len: usize,
}

redacted_debug!(MessagePart);

impl MessagePart {
    /// Platform deduplication key assigned before the first submission.
    pub fn key(&self) -> &str {
        &self.key
    }

    /// Rendered fragment before the IM encoder adds the title, mentions and JSON.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// UTF-8 byte range in the original input, before escaping and fence repair.
    pub fn source_range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// Opening fence inserted when continuing a code block, if any.
    pub fn inserted_prefix(&self) -> &str {
        &self.text[..self.prefix]
    }

    /// Closing fence and any necessary newline inserted by the splitter.
    pub fn inserted_suffix(&self) -> &str {
        &self.text[self.text.len() - self.suffix..]
    }

    /// Size in bytes of the final HTTP request body.
    pub fn encoded_len(&self) -> usize {
        self.encoded_len
    }
}
