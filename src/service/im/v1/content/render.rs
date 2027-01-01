use super::{Attachment, ContentKind, ContentPart};

/// How to present decoded content. All styles may include author-supplied
/// markup. Escape or sanitize them before displaying them in an application.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum RenderStyle {
    /// Visible text. No attachment placeholders or link destinations are added.
    Plain,
    /// Add Markdown syntax to structured titles, links, code and media.
    Markdown,
    /// Show terse labels for non-text parts without exposing resource keys.
    WithPlaceholders,
}

/// A bounded UTF-8 preview, separate from the unmodified message content.
#[derive(Clone, Default, Eq, PartialEq)]
pub struct RenderedText {
    value: String,
    truncated: bool,
}

redacted_debug!(RenderedText);

impl RenderedText {
    /// Borrow the preview, including the ellipsis when it fits.
    pub fn as_str(&self) -> &str {
        &self.value
    }

    /// Consume the preview without copying it.
    pub fn into_string(self) -> String {
        self.value
    }

    /// Whether the output limit prevented a complete preview.
    pub fn is_truncated(&self) -> bool {
        self.truncated
    }
}

struct Output {
    text: RenderedText,
    max: usize,
    pending_break: bool,
}

impl Output {
    fn append(&mut self, piece: &str) {
        if self.text.truncated || piece.is_empty() {
            return;
        }
        if self.pending_break && !self.text.value.is_empty() {
            self.pending_break = false;
            self.append("\n");
            if self.text.truncated {
                return;
            }
        }
        self.pending_break = false;
        let remaining = self.max - self.text.value.len();
        if piece.len() <= remaining {
            self.text.value.push_str(piece);
            return;
        }
        self.text.truncated = true;
        self.text
            .value
            .push_str(&piece[..piece.floor_char_boundary(remaining)]);
        const MARK: &str = "…";
        if self.max >= MARK.len() {
            self.text
                .value
                .truncate(self.text.value.floor_char_boundary(self.max - MARK.len()));
            self.text.value.push_str(MARK);
        }
    }

    fn part(&mut self, style: RenderStyle, part: &ContentPart) {
        let md = style == RenderStyle::Markdown;
        match part {
            ContentPart::Title(text) if md => {
                self.append("**");
                self.append(text);
                self.append("**");
            }
            ContentPart::Title(text) | ContentPart::Text(text) => self.append(text),
            ContentPart::Break => self.pending_break = true,
            ContentPart::Divider if md => self.append("---"),
            ContentPart::Divider => self.pending_break = true,
            ContentPart::Link { text, href } if md => {
                self.append("[");
                self.append(text);
                self.append("](");
                self.append(href);
                self.append(")");
            }
            ContentPart::Link { text, .. } => self.append(text),
            ContentPart::Code { language, text } if md => {
                self.append("```");
                self.append(language.as_deref().unwrap_or_default());
                self.append("\n");
                self.append(text);
                self.append("\n```");
            }
            ContentPart::Code { text, .. } => self.append(text),
            ContentPart::Mention(mention) => {
                let label = mention
                    .name
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&mention.key);
                if !label.starts_with('@') {
                    self.append("@");
                }
                self.append(label);
            }
            ContentPart::Attachment(Attachment::Image(key)) if md => {
                self.append("![image](");
                self.append(key.as_str());
                self.append(")");
            }
            ContentPart::Attachment(attachment) if style != RenderStyle::Plain => {
                self.append(match attachment {
                    Attachment::Image(_) => "[image]",
                    Attachment::Audio { .. } => "[audio]",
                    Attachment::Video { .. } => "[video]",
                    Attachment::File { .. } => "[file]",
                    Attachment::Sticker(_) => "[sticker]",
                });
            }
            ContentPart::Unknown(_) if style == RenderStyle::WithPlaceholders => {
                self.append("[unknown]")
            }
            ContentPart::Unknown(_) | ContentPart::Attachment(_) => {}
        }
    }
}

pub(super) fn render(
    kind: &ContentKind,
    parts: &[ContentPart],
    style: RenderStyle,
    max_bytes: usize,
) -> RenderedText {
    let mut output = Output {
        text: RenderedText::default(),
        max: max_bytes,
        pending_break: false,
    };
    for part in parts {
        output.part(style, part);
        if output.text.truncated {
            break;
        }
    }
    if style == RenderStyle::WithPlaceholders
        && output.text.value.is_empty()
        && !output.text.truncated
    {
        output.append(match kind {
            ContentKind::Interactive { .. } => "[interactive card]",
            ContentKind::Unknown => "[unsupported message]",
            ContentKind::Deleted => "[deleted message]",
            ContentKind::Post => "[post]",
            ContentKind::ShareChat(_) => "[group card]",
            ContentKind::ShareUser(_) => "[contact card]",
            ContentKind::Folder { .. } => "[folder]",
            ContentKind::RedPacket => "[red packet]",
            ContentKind::Location { .. } => "[location]",
            ContentKind::Vote => "[vote]",
            ContentKind::System => "[system message]",
            ContentKind::Todo { .. } => "[todo]",
            ContentKind::Calendar { .. } => "[calendar event]",
            ContentKind::VideoChat { .. } => "[video chat]",
            _ => "",
        });
    }
    output.text
}
