//! Local, bounded expansion of messages returned by a single IM read.

use std::collections::HashMap;

use super::{
    CardFormat, ContentKind, ContentLimit, DecodeOptions, GetMessageResp, Message,
    MessageContentError, MessageReference, RenderedText,
};
use crate::id::{ChatId, MessageId, ThreadId};
use crate::{LarkError, ResponseFieldFailure};

/// Limits for a single [GetMessageResp::expand_forward] call.
#[derive(Clone, Debug)]
#[must_use]
pub struct ForwardOptions {
    items: usize,
    depth: usize,
    text_bytes: usize,
    decode: DecodeOptions,
}

impl Default for ForwardOptions {
    fn default() -> Self {
        Self {
            items: 1024,
            depth: 8,
            text_bytes: 64 * 1024,
            decode: DecodeOptions::default(),
        }
    }
}

impl ForwardOptions {
    /// Reject a response with more than this many items, including the root
    /// and unrelated items. Default 1,024. An unchecked tail could contain a
    /// duplicate root or child.
    pub fn max_items(mut self, count: usize) -> Self {
        self.items = count;
        self
    }

    /// Visit children through this depth. Direct children have depth one.
    /// Zero verifies only the root. Default eight.
    pub fn max_depth(mut self, depth: usize) -> Self {
        self.depth = depth;
        self
    }

    /// Total UTF-8 bytes in all returned previews, including ellipses.
    /// Zero skips body decoding. Default 64 KiB.
    pub fn max_text_bytes(mut self, bytes: usize) -> Self {
        self.text_bytes = bytes;
        self
    }

    /// Set the locale and per-message limits used by the shared content reader.
    pub fn decode_options(mut self, options: DecodeOptions) -> Self {
        self.decode = options;
        self
    }
}

/// A single forwarded item's preview. Raw bodies remain on the original response.
#[derive(Debug)]
#[non_exhaustive]
pub enum ForwardBody {
    /// Another merged forward, followed by its eligible children.
    Container,
    /// A removed message. Neither its body nor any children are read.
    Deleted,
    /// Visible text from a known content type. Media can have no visible text.
    Text(RenderedText),
    /// The message type or card format is unknown.
    Unknown,
    /// This body failed local decoding or exceeded a per-message limit.
    Unreadable(LarkError),
    /// The aggregate text budget was exhausted before reading this body.
    Omitted,
}

/// A descendant of the verified root. Source IDs describe the forwarded item
/// only. They cannot establish access to either conversation.
#[derive(Debug)]
#[non_exhaustive]
pub struct ForwardEntry<'a> {
    /// Unique message identifier within the response.
    pub message_id: &'a MessageId,
    /// Enclosing merged forward.
    pub upper_message_id: &'a MessageId,
    /// Number of parent links to the verified root.
    pub depth: usize,
    /// Valid source chat identifier, when supplied.
    pub source_chat_id: Option<&'a ChatId>,
    /// Valid source thread identifier, when supplied.
    pub source_thread_id: Option<&'a ThreadId>,
    /// Bounded preview or a marker explaining why no text is available.
    pub body: ForwardBody,
}

/// Local expansion in depth-first order. Children of the same parent retain
/// the order of the response, regardless of their timestamps.
#[derive(Debug)]
#[non_exhaustive]
pub struct ForwardExpansion<'a> {
    /// All visited descendants. The selected root is excluded.
    pub entries: Vec<ForwardEntry<'a>>,
    /// Number of unvisited input items other than the root, including
    /// unrelated, malformed, duplicate, unreachable and over-depth items.
    pub omitted_items: usize,
    /// A reachable container had children beyond the permitted depth.
    pub depth_limited: bool,
    /// At least one preview was clipped or skipped by a text limit.
    pub text_limited: bool,
}

struct Children<'a> {
    unique: HashMap<&'a MessageId, Option<&'a Message>>,
    ordered: HashMap<&'a MessageId, Vec<&'a MessageId>>,
}

impl<'a> Children<'a> {
    fn index(items: &'a [Message]) -> Self {
        let mut index = Self {
            unique: HashMap::new(),
            ordered: HashMap::new(),
        };
        for item in items {
            let Some(id) = item.message_id.valid() else {
                continue;
            };
            index
                .unique
                .entry(id)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(item));
            if let Some(parent) = item.upper_message_id.valid() {
                index.ordered.entry(parent).or_default().push(id);
            }
        }
        index
    }
}

struct Previews {
    remaining: usize,
    decode: DecodeOptions,
    limited: bool,
}

impl Previews {
    fn read(&mut self, item: &Message) -> ForwardBody {
        if item.deleted == Some(true) {
            return ForwardBody::Deleted;
        }
        if item.msg_type.as_str() == Some("merge_forward") {
            return ForwardBody::Container;
        }
        if self.remaining == 0 {
            self.limited = true;
            return ForwardBody::Omitted;
        }
        self.decode.cap_text_bytes(self.remaining);
        let decoded = match item.decode_content(&self.decode) {
            Ok(decoded) => decoded,
            Err(error) => return ForwardBody::Unreadable(error),
        };
        if matches!(
            decoded.kind(),
            ContentKind::Unknown
                | ContentKind::Interactive {
                    format: CardFormat::Unknown,
                    ..
                }
        ) {
            return ForwardBody::Unknown;
        }
        let text = decoded.into_text();
        self.remaining -= text.as_str().len();
        self.limited |= text.is_truncated();
        ForwardBody::Text(text)
    }
}

impl GetMessageResp {
    /// Expand one live, top-level merged forward in memory. This uses the
    /// same scope checks as [Self::resolve] and never fetches missing content.
    ///
    /// Every edge must have an explicit `upper_message_id`. Duplicate IDs,
    /// invalid links and disconnected cycles are excluded with their subtrees.
    /// Only live merged forwards can enclose other entries. The input bound
    /// applies to the whole response before any partial result is considered.
    /// Exceeding it returns [MessageContentError::Limit] with [ContentLimit::ForwardItems].
    pub fn expand_forward(
        &self,
        reference: MessageReference<'_>,
        options: &ForwardOptions,
    ) -> Result<ForwardExpansion<'_>, LarkError> {
        let items = self.items()?;
        if items.len() > options.items {
            return Err(MessageContentError::Limit(ContentLimit::ForwardItems).into());
        }
        let root = self.resolve(reference)?;
        if root.msg_type.as_str() != Some("merge_forward") {
            return Err(self
                .api_resp
                .invalid_field("data.items[].msg_type", ResponseFieldFailure::Invalid));
        }
        let root_id = root
            .message_id
            .response_field(&self.api_resp, "data.items[].message_id")?;
        let index = Children::index(items);
        let mut previews = Previews {
            remaining: options.text_bytes,
            decode: options.decode.clone(),
            limited: false,
        };
        let mut entries = Vec::new();
        let mut depth_limited = false;
        // A unique item has at most one parent. Since the verified root has
        // none, a cycle cannot be reached without passing through a duplicate.
        let mut pending = vec![(root_id, 0, None)];
        while let Some((id, depth, upper)) = pending.pop() {
            if let Some(parent) = upper {
                let Some(&Some(item)) = index.unique.get(id) else {
                    continue;
                };
                let body = previews.read(item);
                let container = matches!(body, ForwardBody::Container);
                entries.push(ForwardEntry {
                    message_id: id,
                    upper_message_id: parent,
                    depth,
                    source_chat_id: item.chat_id.valid(),
                    source_thread_id: item.thread_id.valid(),
                    body,
                });
                if !container {
                    continue;
                }
            }
            if let Some(children) = index.ordered.get(id) {
                if depth == options.depth {
                    depth_limited = true;
                    continue;
                }
                pending.extend(
                    children
                        .iter()
                        .rev()
                        .map(|&child| (child, depth + 1, Some(id))),
                );
            }
        }
        Ok(ForwardExpansion {
            omitted_items: items.len() - 1 - entries.len(),
            entries,
            depth_limited,
            text_limited: previews.limited,
        })
    }
}
