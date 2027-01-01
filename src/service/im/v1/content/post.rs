use std::collections::HashMap;

use serde_json::Value;

use super::decode::{Reader, array, attachment, optional, required};
use super::{Attachment, ContentPart, MessageContentError};

pub(super) fn document(reader: &mut Reader<'_>, value: &Value) -> Result<(), MessageContentError> {
    let fields = ["title", "content", "content_v2"];
    let direct = |item: &Value| fields.iter().any(|field| item.get(field).is_some());
    let post = if direct(value) {
        value
    } else {
        reader
            .localized(value)
            .ok_or(MessageContentError::Missing("content"))?
    };
    if !direct(post) {
        return Err(MessageContentError::Missing("content"));
    }
    if let Some(title) = optional(post, "title")?.filter(|s| !s.is_empty()) {
        reader.push(ContentPart::Title(title.to_owned()))?;
    }
    // The API can return both a simplified conversion and its richer source.
    // Only display one copy. A title is independent of either body.
    let rows = match array(post, "content_v2")? {
        Some(rows) if !rows.is_empty() => rows,
        _ => array(post, "content")?.unwrap_or_default(),
    };
    let mut markup = Markup::default();
    for row in rows {
        reader.line()?;
        for item in row
            .as_array()
            .ok_or(MessageContentError::WrongType("paragraph"))?
        {
            let tag = required(item, "tag")?;
            match tag {
                "text" | "md" => markup.read(reader, required(item, "text")?, tag == "md")?,
                "a" => reader.push(ContentPart::Link {
                    text: required(item, "text")?.to_owned(),
                    href: required(item, "href")?.to_owned(),
                })?,
                "at" => reader.mention(
                    required(item, "user_id")?,
                    optional(item, "user_name")?.or(optional(item, "text")?),
                )?,
                "img" | "image" | "file" | "media" | "video" | "audio" | "sticker" => {
                    reader.push(ContentPart::Attachment(attachment(tag, item)?))?;
                }
                "code_block" | "code" => reader.push(ContentPart::Code {
                    language: optional(item, "language")?.map(str::to_owned),
                    text: required(item, "text")?.to_owned(),
                })?,
                "emotion" => reader.text(required(item, "emoji_type")?)?,
                "hr" => reader.push(ContentPart::Divider)?,
                "br" => reader.line()?,
                _ => reader.push(ContentPart::Unknown(tag.to_owned()))?,
            }
        }
    }
    Ok(())
}

pub(super) fn inline(
    reader: &mut Reader<'_>,
    text: &str,
    markdown: bool,
) -> Result<(), MessageContentError> {
    Markup::default().read(reader, text, markdown)
}

#[derive(Default)]
struct Markup {
    fence: Option<(u8, usize)>,
}

impl Markup {
    fn read(
        &mut self,
        reader: &mut Reader<'_>,
        text: &str,
        markdown: bool,
    ) -> Result<(), MessageContentError> {
        for line in text.split_inclusive('\n') {
            let trimmed = line.trim_start();
            let marker = trimmed.as_bytes().first().copied();
            let count = trimmed
                .bytes()
                .take_while(|byte| Some(*byte) == marker)
                .count();
            if let Some((delimiter, length)) = self.fence {
                if marker == Some(delimiter)
                    && count >= length
                    && trimmed[count..].trim().is_empty()
                {
                    self.fence = None;
                }
                reader.text(line)?;
            } else if let Some(delimiter @ (b'`' | b'~')) = marker
                && count >= 3
            {
                self.fence = Some((delimiter, count));
                reader.text(line)?;
            } else {
                line_parts(reader, line, markdown)?;
            }
        }
        Ok(())
    }
}

// Record the last run for each width once. Unmatched backticks are literal,
// and finding a possible closing delimiter never rescans the rest of a line.
fn last_backticks(line: &str) -> HashMap<usize, usize> {
    let mut last = HashMap::new();
    let mut rest = line;
    while let Some(index) = rest.find('`') {
        rest = &rest[index..];
        let width = rest.bytes().take_while(|byte| *byte == b'`').count();
        last.insert(width, rest.len());
        rest = &rest[width..];
    }
    last
}

fn line_parts(
    reader: &mut Reader<'_>,
    line: &str,
    markdown: bool,
) -> Result<(), MessageContentError> {
    let last = last_backticks(line);
    let mut rest = line;
    let mut start = 0;
    let mut code = 0;
    while let Some(index) = rest[start..].find(['@', '<', '!', '`', '\\']) {
        start += index;
        let suffix = &rest[start..];
        let marker = suffix.as_bytes()[0];
        if marker == b'`' {
            let length = suffix.bytes().take_while(|byte| *byte == b'`').count();
            if code == 0
                && last
                    .get(&length)
                    .is_some_and(|remaining| *remaining < suffix.len())
            {
                code = length;
            } else if length == code {
                code = 0;
            }
            start += length;
            continue;
        }
        if code != 0 {
            start += 1;
            continue;
        }
        if marker == b'\\' {
            start += 1 + suffix[1..].chars().next().map_or(0, char::len_utf8);
            continue;
        }
        if let Some(key) = placeholder(suffix) {
            reader.text(&rest[..start])?;
            reader.mention(key, None)?;
            rest = &suffix[key.len()..];
        } else if markdown && let Some((key, name, tail)) = at_element(suffix) {
            reader.text(&rest[..start])?;
            reader.mention(key, Some(name))?;
            rest = tail;
        } else if markdown && let Some((key, tail)) = image(suffix) {
            reader.text(&rest[..start])?;
            reader.push(ContentPart::Attachment(Attachment::Image(
                key.parse()
                    .map_err(|_| MessageContentError::Invalid("image_key"))?,
            )))?;
            rest = tail;
        } else {
            start += 1;
            continue;
        }
        start = 0;
    }
    reader.text(rest)
}

fn placeholder(text: &str) -> Option<&str> {
    let end = if let Some(number) = text.strip_prefix("@_user_") {
        let digits = number.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        "@_user_".len() + digits
    } else {
        text.strip_prefix("@_all")?;
        "@_all".len()
    };
    if text[end..].starts_with(|ch: char| ch.is_ascii_alphanumeric() || ch == '_') {
        return None;
    }
    Some(&text[..end])
}

// Bound lookahead to the current token. Malformed runs of opening markers
// never cause repeated full scans of the rest of the input.
fn at_element(text: &str) -> Option<(&str, &str, &str)> {
    let attrs = text.strip_prefix("<at ")?;
    let end = attrs.find(['<', '>'])?;
    let after = attrs[end..].strip_prefix('>')?;
    let key = attrs[..end].split_whitespace().find_map(|field| {
        let raw = field
            .strip_prefix("user_id=")
            .or_else(|| field.strip_prefix("id="))?;
        match raw.as_bytes().first()? {
            b'"' => raw.strip_prefix('"')?.strip_suffix('"'),
            b'\'' => raw.strip_prefix('\'')?.strip_suffix('\''),
            _ => Some(raw),
        }
    })?;
    let close = after.find('<')?;
    Some((key, &after[..close], after[close..].strip_prefix("</at>")?))
}

fn image(text: &str) -> Option<(&str, &str)> {
    let alt = text.strip_prefix("![")?;
    let end = alt.find(['[', ']'])?;
    let value = alt[end..].strip_prefix("](")?;
    let close = value.find(['[', ')'])?;
    let key = &value[..close];
    if !key.starts_with("img_")
        || key.len() == 4
        || key.contains([':', '/', '\\'])
        || key.contains(char::is_whitespace)
    {
        return None;
    }
    Some((key, value[close..].strip_prefix(')')?))
}
