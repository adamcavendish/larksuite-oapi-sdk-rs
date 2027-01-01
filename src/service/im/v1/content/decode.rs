use std::collections::HashMap;

use serde_json::Value;

use super::budget::Budget;
use super::{
    Attachment, ContentKind, ContentMention, ContentPart, DecodeOptions, DecodedContent,
    MessageContentError, RenderStyle, card, post, render,
};

pub(super) struct Reader<'a> {
    pub(super) budget: Budget,
    pub(super) parts: Vec<ContentPart>,
    preferred: Option<&'a str>,
    selected: Option<String>,
    mentions: HashMap<&'a str, &'a str>,
}

pub(super) fn content<'a>(
    message_type: Option<&'a str>,
    raw: Option<&'a str>,
    deleted: bool,
    options: &DecodeOptions,
    mentions: impl Iterator<Item = (&'a str, &'a str)>,
) -> Result<DecodedContent<'a>, MessageContentError> {
    let mut reader = Reader {
        budget: Budget::new(options),
        parts: Vec::new(),
        preferred: options.locale.as_deref(),
        selected: None,
        mentions: HashMap::new(),
    };
    let kind = if deleted {
        ContentKind::Deleted
    } else {
        let kind = message_type
            .filter(|value| !value.trim().is_empty())
            .ok_or(MessageContentError::Missing("message_type"))?;
        if matches!(kind, "text" | "post" | "interactive" | "todo") {
            for (key, name) in mentions {
                reader.budget.node()?;
                reader.budget.input(key.len().saturating_add(name.len()))?;
                if !key.is_empty() && !name.is_empty() {
                    reader.mentions.entry(key).or_insert(name);
                }
            }
        }
        reader.read(kind, raw)?
    };
    Ok(DecodedContent {
        message_type,
        raw,
        text: render::render(&kind, &reader.parts, RenderStyle::Plain, options.text_bytes),
        kind,
        locale: reader.selected,
        parts: reader.parts,
    })
}

impl Reader<'_> {
    fn read(&mut self, kind: &str, raw: Option<&str>) -> Result<ContentKind, MessageContentError> {
        if !matches!(
            kind,
            "text"
                | "post"
                | "image"
                | "file"
                | "audio"
                | "media"
                | "video"
                | "sticker"
                | "interactive"
                | "share_chat"
                | "share_user"
                | "merge_forward"
                | "folder"
                | "hongbao"
                | "location"
                | "system"
                | "vote"
                | "video_chat"
                | "calendar"
                | "general_calendar"
                | "share_calendar_event"
                | "todo"
        ) {
            return Ok(ContentKind::Unknown);
        }
        let raw = raw.ok_or(MessageContentError::Missing("content"))?;
        if kind == "merge_forward" && raw == "Merged and Forwarded Message" {
            self.budget.input(raw.len())?;
            self.text(raw)?;
            return Ok(ContentKind::MergeForward);
        }
        let parsed = self.budget.parse(raw, "content")?;
        let value = self.budget.unpack(parsed, "content")?;
        if !value.is_object() {
            return Err(MessageContentError::WrongType("content"));
        }
        Ok(match kind {
            "text" => {
                post::inline(self, required(&value, "text")?, false)?;
                ContentKind::Text
            }
            "post" => {
                post::document(self, &value)?;
                ContentKind::Post
            }
            "interactive" => card::document(self, value)?,
            "image" | "file" | "audio" | "sticker" | "media" | "video" => {
                let resource = attachment(kind, &value)?;
                let kind = match resource {
                    Attachment::Image(_) => ContentKind::Image,
                    Attachment::File { .. } => ContentKind::File,
                    Attachment::Audio { .. } => ContentKind::Audio,
                    Attachment::Video { .. } => ContentKind::Video,
                    Attachment::Sticker(_) => ContentKind::Sticker,
                };
                self.push(ContentPart::Attachment(resource))?;
                kind
            }
            "share_chat" => {
                self.budget.expand(required(&value, "chat_id")?.len())?;
                ContentKind::ShareChat(identifier(&value, "chat_id")?)
            }
            "share_user" => {
                self.budget.expand(required(&value, "user_id")?.len())?;
                ContentKind::ShareUser(identifier(&value, "user_id")?)
            }
            "merge_forward" => {
                self.text(required(&value, "content")?)?;
                ContentKind::MergeForward
            }
            "folder" => {
                let key = required(&value, "file_key")?;
                if key.trim().is_empty() {
                    return Err(MessageContentError::Invalid("file_key"));
                }
                let name = optional(&value, "file_name")?;
                self.budget.expand(key.len() + name.map_or(0, str::len))?;
                if let Some(name) = name {
                    self.text(name)?;
                }
                ContentKind::Folder {
                    key: key.into(),
                    name: name.map(str::to_owned),
                }
            }
            "hongbao" => {
                if let Some(text) = optional(&value, "text")? {
                    self.text(text)?;
                }
                ContentKind::RedPacket
            }
            "location" => {
                if let Some(name) = optional(&value, "name")? {
                    self.text(name)?;
                }
                let latitude = scalar(&value, "latitude")?;
                let longitude = scalar(&value, "longitude")?;
                self.budget.expand(
                    latitude.as_ref().map_or(0, String::len)
                        + longitude.as_ref().map_or(0, String::len),
                )?;
                ContentKind::Location {
                    latitude,
                    longitude,
                }
            }
            "system" => {
                self.system(&value)?;
                ContentKind::System
            }
            "vote" => {
                if let Some(topic) = optional(&value, "topic")? {
                    self.text(topic)?;
                }
                if let Some(options) = array(&value, "options")? {
                    for option in options {
                        self.line()?;
                        self.text(
                            option
                                .as_str()
                                .ok_or(MessageContentError::WrongType("options"))?,
                        )?;
                    }
                }
                ContentKind::Vote
            }
            "video_chat" => {
                if let Some(topic) = optional(&value, "topic")? {
                    self.text(topic)?;
                }
                ContentKind::VideoChat {
                    start_time_ms: integer(&value, "start_time")?,
                }
            }
            "calendar" | "general_calendar" | "share_calendar_event" => {
                if let Some(summary) = optional(&value, "summary")? {
                    self.text(summary)?;
                }
                ContentKind::Calendar {
                    start_time_ms: integer(&value, "start_time")?,
                    end_time_ms: integer(&value, "end_time")?,
                }
            }
            "todo" => {
                if let Some(summary) = value.get("summary") {
                    post::document(self, summary)?;
                }
                ContentKind::Todo {
                    due_time_ms: integer(&value, "due_time")?,
                }
            }
            _ => ContentKind::Unknown,
        })
    }

    pub(super) fn push(&mut self, part: ContentPart) -> Result<(), MessageContentError> {
        self.budget.node()?;
        self.budget.expand(size(&part))?;
        self.parts.push(part);
        Ok(())
    }

    pub(super) fn text(&mut self, text: &str) -> Result<(), MessageContentError> {
        if !text.is_empty() {
            self.push(ContentPart::Text(text.to_owned()))?;
        }
        Ok(())
    }

    pub(super) fn line(&mut self) -> Result<(), MessageContentError> {
        if !matches!(self.parts.last(), None | Some(ContentPart::Break)) {
            self.push(ContentPart::Break)?;
        }
        Ok(())
    }

    pub(super) fn mention(
        &mut self,
        key: &str,
        name: Option<&str>,
    ) -> Result<(), MessageContentError> {
        if key.trim().is_empty() {
            return Err(MessageContentError::Invalid("user_id"));
        }
        let name = if matches!(key, "all" | "@_all") {
            Some("all")
        } else {
            self.mentions
                .get(key)
                .copied()
                .or(name.filter(|s| !s.is_empty()))
        };
        self.push(ContentPart::Mention(ContentMention {
            key: key.to_owned(),
            name: name.map(str::to_owned),
        }))
    }

    pub(super) fn localized<'a>(&mut self, field: &'a Value) -> Option<&'a Value> {
        let entries = field.as_object()?;
        let preferred = self
            .preferred
            .into_iter()
            .chain(["zh_cn", "en_us", "ja_jp"]);
        let (locale, value) = preferred
            .filter(|key| locale_name(key))
            .find_map(|key| entries.get_key_value(key))
            .or_else(|| {
                entries
                    .iter()
                    .filter(|(key, _)| locale_name(key))
                    .min_by_key(|(key, _)| *key)
            })?;
        self.selected.get_or_insert_with(|| locale.clone());
        Some(value)
    }

    // Only expand placeholders present in the original template. Substituted
    // values cannot insert new expressions or trigger exponential expansion.
    fn system(&mut self, value: &Value) -> Result<(), MessageContentError> {
        let mut rest = required(value, "template")?;
        while let Some((before, tail)) = rest.split_once('{') {
            let Some((key, after)) = tail.split_once('}') else {
                break;
            };
            self.text(before)?;
            let item = value.get(key);
            match item {
                Some(Value::String(text)) if key != "template" => self.text(text)?,
                Some(Value::Array(names)) => {
                    for (index, name) in names.iter().enumerate() {
                        self.budget.node()?;
                        if index > 0 {
                            self.text(", ")?;
                        }
                        self.text(
                            name.as_str()
                                .ok_or(MessageContentError::WrongType("template"))?,
                        )?;
                    }
                }
                Some(item) if key == "divider_text" => {
                    if let Some(text) = item
                        .get("i18n_text")
                        .and_then(|map| self.localized(map))
                        .and_then(Value::as_str)
                        .or(optional(item, "text")?)
                    {
                        self.text(text)?;
                    }
                }
                _ => self.text(&rest[before.len()..rest.len() - after.len()])?,
            }
            rest = after;
        }
        self.text(rest)
    }
}

fn locale_name(key: &str) -> bool {
    key.split_once('_').is_some_and(|(language, region)| {
        (2..=3).contains(&language.len())
            && region.len() == 2
            && language
                .bytes()
                .chain(region.bytes())
                .all(|byte| byte.is_ascii_alphabetic())
    })
}

fn size(part: &ContentPart) -> usize {
    match part {
        ContentPart::Title(s) | ContentPart::Text(s) | ContentPart::Unknown(s) => s.len(),
        ContentPart::Break | ContentPart::Divider => 0,
        ContentPart::Link { text, href } => text.len() + href.len(),
        ContentPart::Code { language, text } => {
            text.len() + language.as_ref().map_or(0, String::len)
        }
        ContentPart::Mention(value) => value.key.len() + value.name.as_ref().map_or(0, String::len),
        ContentPart::Attachment(value) => match value {
            Attachment::Image(key) => key.as_str().len(),
            Attachment::File {
                file_key,
                file_name,
            } => file_key.as_str().len() + file_name.as_ref().map_or(0, String::len),
            Attachment::Video {
                file_key,
                file_name,
                cover_image_key,
                ..
            } => {
                file_key.as_str().len()
                    + file_name.as_ref().map_or(0, String::len)
                    + cover_image_key.as_ref().map_or(0, |key| key.as_str().len())
            }
            Attachment::Audio { file_key, .. } | Attachment::Sticker(file_key) => {
                file_key.as_str().len()
            }
        },
    }
}

pub(super) fn required<'a>(
    value: &'a Value,
    key: &'static str,
) -> Result<&'a str, MessageContentError> {
    optional(value, key)?.ok_or(MessageContentError::Missing(key))
}

pub(super) fn optional<'a>(
    value: &'a Value,
    key: &'static str,
) -> Result<Option<&'a str>, MessageContentError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        _ => Err(MessageContentError::WrongType(key)),
    }
}

pub(super) fn array<'a>(
    value: &'a Value,
    key: &'static str,
) -> Result<Option<&'a [Value]>, MessageContentError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => Ok(Some(items)),
        _ => Err(MessageContentError::WrongType(key)),
    }
}

fn scalar(value: &Value, key: &'static str) -> Result<Option<String>, MessageContentError> {
    if let Some(Value::Number(number)) = value.get(key) {
        return Ok(Some(number.to_string()));
    }
    Ok(optional(value, key)?.map(str::to_owned))
}

fn integer(value: &Value, key: &'static str) -> Result<Option<i64>, MessageContentError> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_i64()
            .or_else(|| value.as_str()?.parse().ok())
            .map(Some)
            .ok_or(MessageContentError::Invalid(key)),
    }
}

fn identifier<T: std::str::FromStr>(
    value: &Value,
    key: &'static str,
) -> Result<T, MessageContentError> {
    required(value, key)?
        .parse()
        .map_err(|_| MessageContentError::Invalid(key))
}

pub(super) fn attachment(kind: &str, value: &Value) -> Result<Attachment, MessageContentError> {
    if matches!(kind, "image" | "img") {
        return Ok(Attachment::Image(identifier(value, "image_key")?));
    }
    let file_key = identifier(value, "file_key")?;
    if kind == "file" {
        return Ok(Attachment::File {
            file_key,
            file_name: optional(value, "file_name")?.map(str::to_owned),
        });
    }
    if kind == "sticker" {
        return Ok(Attachment::Sticker(file_key));
    }
    let duration_ms = integer(value, "duration")?;
    if duration_ms.is_some_and(|duration| duration < 0) {
        return Err(MessageContentError::Invalid("duration"));
    }
    match kind {
        "audio" => Ok(Attachment::Audio {
            file_key,
            duration_ms,
        }),
        "video" | "media" => Ok(Attachment::Video {
            file_key,
            file_name: optional(value, "file_name")?.map(str::to_owned),
            duration_ms,
            cover_image_key: optional(value, "image_key")?
                .map(|key| {
                    key.parse()
                        .map_err(|_| MessageContentError::Invalid("image_key"))
                })
                .transpose()?,
        }),
        _ => Err(MessageContentError::Invalid("tag")),
    }
}
