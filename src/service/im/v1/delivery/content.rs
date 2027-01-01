//! Outbound message bodies. Incoming messages stay in the receive model
//! until an application chooses what should be sent.

use std::borrow::Cow;
use std::collections::BTreeMap;

use serde::{Serialize, Serializer};

use super::super::{Attachment, MessageType};
use crate::LarkError;
use crate::card::SendReadyCard;
use crate::id::{ChatId, FileKey, ImageKey, OpenId, PersonId};

/// An explicit mention. A missing user never turns into a mention of everyone.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum MentionTarget {
    /// Mention one person in a selected ID namespace.
    Person(PersonId),
    /// Mention everyone in the chat. The service checks permissions.
    Everyone,
}

redacted_debug!(MentionTarget);

impl MentionTarget {
    fn as_str(&self) -> &str {
        match self {
            Self::Person(id) => id.as_str(),
            Self::Everyone => "all",
        }
    }

    fn validate(&self) -> Result<(), LarkError> {
        if !matches!(self, Self::Everyone) && self.as_str() == "all" {
            return Err(LarkError::invalid_parameter("user_id"));
        }
        Ok(())
    }
}

impl Serialize for MentionTarget {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// One element of a rich-text post. Markdown, images and videos each
/// occupy an entire paragraph.
#[derive(Clone, Serialize)]
#[serde(tag = "tag", rename_all = "snake_case")]
#[non_exhaustive]
pub enum PostElement {
    /// Plain text in the paragraph.
    Text {
        /// Content as supplied by the caller.
        text: String,
    },
    /// A named hyperlink.
    #[serde(rename = "a")]
    Link {
        /// Content as supplied by the caller.
        text: String,
        /// Link destination.
        href: String,
    },
    /// A user or an explicit mention of everyone.
    #[serde(rename = "at")]
    Mention {
        /// Mention target.
        user_id: MentionTarget,
    },
    /// A standalone image.
    #[serde(rename = "img")]
    Image {
        /// Uploaded image key.
        image_key: ImageKey,
    },
    /// A standalone video with an optional cover.
    #[serde(rename = "media")]
    Video {
        /// Uploaded video key.
        file_key: FileKey,
        #[serde(skip_serializing_if = "Option::is_none")]
        /// Cover image key when present.
        image_key: Option<ImageKey>,
    },
    /// A platform emoji.
    Emotion {
        /// Name from the platform emoji catalog.
        emoji_type: String,
    },
    /// A code block with optional syntax highlighting.
    CodeBlock {
        /// Content as supplied by the caller.
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        /// Language for syntax highlighting.
        language: Option<String>,
    },
    /// A horizontal rule.
    #[serde(rename = "hr")]
    Divider,
    /// A standalone Markdown paragraph.
    #[serde(rename = "md")]
    Markdown {
        /// Content as supplied by the caller.
        text: String,
    },
}

redacted_debug!(PostElement);

impl PostElement {
    fn validate(&self, alone: bool) -> Result<(), LarkError> {
        match self {
            Self::Image { .. } | Self::Video { .. } | Self::Markdown { .. } if !alone => {
                return Err(LarkError::invalid_parameter("post.paragraph"));
            }
            Self::Link { text, href } if text.is_empty() || href.trim().is_empty() => {
                return Err(LarkError::invalid_parameter("post.link"));
            }
            Self::Markdown { text } | Self::Text { text } | Self::CodeBlock { text, .. }
                if text.is_empty() =>
            {
                return Err(LarkError::missing_parameter("post.text"));
            }
            Self::Mention { user_id } => user_id.validate()?,
            Self::Emotion { emoji_type } if emoji_type.trim().is_empty() => {
                return Err(LarkError::missing_parameter("post.emoji_type"));
            }
            _ => {}
        }
        Ok(())
    }
}

/// Ordered paragraphs for a single language of a post.
#[derive(Clone, Serialize)]
#[must_use]
pub struct PostBody {
    title: String,
    content: Vec<Vec<PostElement>>,
}

redacted_debug!(PostBody);

impl PostBody {
    /// Start one language variant. Supply an empty title to omit a visible heading.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            content: Vec::new(),
        }
    }

    /// Append one paragraph, preserving element order.
    pub fn paragraph(mut self, elements: impl IntoIterator<Item = PostElement>) -> Self {
        self.content.push(elements.into_iter().collect());
        self
    }

    /// Send Markdown verbatim in its own paragraph, including supported platform extensions.
    pub fn markdown(self, text: impl Into<String>) -> Self {
        self.paragraph([PostElement::Markdown { text: text.into() }])
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.content.is_empty() {
            return Err(LarkError::missing_parameter("post.content"));
        }
        for row in &self.content {
            if row.is_empty() {
                return Err(LarkError::missing_parameter("post.paragraph"));
            }
            for item in row {
                item.validate(row.len() == 1)?;
            }
        }
        Ok(())
    }
}

/// A post with one or more language variants. Language keys follow the
/// platform spelling, such as `zh_cn` or `en_us`.
#[derive(Clone, Serialize)]
#[serde(transparent)]
#[must_use]
pub struct RichPost(BTreeMap<String, PostBody>);

redacted_debug!(RichPost);

impl RichPost {
    /// Start a post in one language, such as `en_us`.
    pub fn new(locale: impl Into<String>, body: PostBody) -> Self {
        Self(BTreeMap::from([(locale.into(), body)]))
    }

    /// Insert a translation, replacing any previous body for that language.
    pub fn translation(mut self, locale: impl Into<String>, body: PostBody) -> Self {
        self.0.insert(locale.into(), body);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        for (locale, body) in &self.0 {
            if locale.trim().is_empty() {
                return Err(LarkError::missing_parameter("post.locale"));
            }
            body.validate()?;
        }
        Ok(())
    }
}

/// Contents accepted by the message editing (PUT) endpoint.
#[derive(Clone)]
#[non_exhaustive]
pub enum EditableContent {
    /// A text message including any explicit platform markup.
    Text(String),
    /// A rich-text post, potentially containing Markdown.
    Post(RichPost),
}

redacted_debug!(EditableContent);

impl EditableContent {
    pub(super) fn encode(&self) -> Result<(&'static str, String), LarkError> {
        match self {
            Self::Text(text) => {
                if text.is_empty() {
                    return Err(LarkError::missing_parameter("text"));
                }
                Ok((MessageType::TEXT, json(&Text { text })?))
            }
            Self::Post(post) => {
                post.validate()?;
                Ok((MessageType::POST, json(post)?))
            }
        }
    }
}

#[derive(Serialize)]
struct Text<'a> {
    text: &'a str,
}

#[derive(Clone, Serialize)]
struct File {
    file_key: FileKey,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_key: Option<ImageKey>,
}

#[derive(Serialize)]
struct Image<'a> {
    image_key: &'a ImageKey,
}

#[derive(Serialize)]
struct ShareChat<'a> {
    chat_id: &'a ChatId,
}

#[derive(Serialize)]
struct ShareUser<'a> {
    user_id: &'a OpenId,
}

/// One sendable message. Its kind and wire content always come from
/// the same constructor. It cannot trigger an upload or split itself.
#[derive(Clone)]
pub struct OutboundContent(Body);

redacted_debug!(OutboundContent);

#[derive(Clone)]
enum Body {
    Editable(EditableContent),
    Image(ImageKey),
    File(&'static str, File),
    ShareChat(ChatId),
    ShareUser(OpenId),
    Card(String),
}

impl OutboundContent {
    /// Plain text. Lark interprets supported text tags, including mentions.
    pub fn text(text: impl Into<String>) -> Self {
        Self(Body::Editable(EditableContent::Text(text.into())))
    }

    /// Prefix a text message with mentions. Names and IDs are escaped
    /// independently of the caller's text.
    pub fn text_with_mentions<'a>(
        text: &str,
        mentions: impl IntoIterator<Item = (&'a MentionTarget, &'a str)>,
    ) -> Result<Self, LarkError> {
        let mut result = String::new();
        for (target, label) in mentions {
            target.validate()?;
            result.push_str(r#"<at user_id=""#);
            escape_text(&mut result, target.as_str());
            result.push_str(r#"">"#);
            escape_text(&mut result, label);
            result.push_str("</at> ");
        }
        result.push_str(text);
        Ok(Self::text(result))
    }

    /// One Markdown paragraph in a `zh_cn` post. For translated posts or
    /// structured mentions, build a [RichPost].
    pub fn markdown(markdown: impl Into<String>) -> Self {
        Self::post(RichPost::new("zh_cn", PostBody::new("").markdown(markdown)))
    }

    /// Use an explicitly structured post.
    pub fn post(post: RichPost) -> Self {
        Self(Body::Editable(EditableContent::Post(post)))
    }

    /// Use a checked document, a published template or a CardKit entity.
    pub fn card(card: &impl SendReadyCard) -> Result<Self, LarkError> {
        Ok(Self(Body::Card(card.encoded_content()?)))
    }

    /// Reference an attachment by key. Bots can send files they uploaded
    /// and stickers they received. A download key alone does not grant
    /// permission to send the resource (platform code 230017).
    pub fn attachment(attachment: &Attachment) -> Self {
        let (kind, file_key, image_key) = match attachment {
            Attachment::Image(key) => return Self(Body::Image(key.clone())),
            Attachment::File { file_key, .. } => (MessageType::FILE, file_key, None),
            Attachment::Audio { file_key, .. } => (MessageType::AUDIO, file_key, None),
            Attachment::Video {
                file_key,
                cover_image_key,
                ..
            } => (MessageType::MEDIA, file_key, cover_image_key.clone()),
            Attachment::Sticker(file_key) => (MessageType::STICKER, file_key, None),
        };
        Self(Body::File(
            kind,
            File {
                file_key: file_key.clone(),
                image_key,
            },
        ))
    }

    /// Share a chat contact card by its chat ID.
    pub fn share_chat(id: ChatId) -> Self {
        Self(Body::ShareChat(id))
    }

    /// The protocol calls this field `user_id` but requires an Open ID.
    pub fn share_user(id: OpenId) -> Self {
        Self(Body::ShareUser(id))
    }

    pub(super) fn encode(&self) -> Result<(&'static str, Cow<'_, str>), LarkError> {
        let (kind, content) = match &self.0 {
            Body::Editable(content) => content.encode()?,
            Body::Card(content) => return Ok((MessageType::INTERACTIVE, Cow::Borrowed(content))),
            Body::ShareChat(chat_id) => (MessageType::SHARE_CHAT, json(&ShareChat { chat_id })?),
            Body::ShareUser(user_id) => (MessageType::SHARE_USER, json(&ShareUser { user_id })?),
            Body::Image(image_key) => (MessageType::IMAGE, json(&Image { image_key })?),
            Body::File(kind, file) => (*kind, json(file)?),
        };
        Ok((kind, Cow::Owned(content)))
    }
}

fn escape_text(result: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '"' => result.push_str("&quot;"),
            _ => result.push(ch),
        }
    }
}

fn json(value: &impl Serialize) -> Result<String, LarkError> {
    serde_json::to_string(value).map_err(LarkError::json_encode)
}
