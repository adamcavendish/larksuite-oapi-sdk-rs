use std::borrow::Cow;

use serde_json::Value;

use super::decode::{Reader, array, optional};
use super::{Attachment, CardFormat, ContentKind, ContentPart, MessageContentError, post};

pub(super) fn document(
    reader: &mut Reader<'_>,
    mut root: Value,
) -> Result<ContentKind, MessageContentError> {
    let wrapped = root.get("json_card").is_some();
    let show_document = visible(&root);
    let hint = schema(root.get("card_schema"))?;
    let format = |format| ContentKind::Interactive { format, wrapped };
    if hint == Some(CardFormat::Unknown) {
        return Ok(format(CardFormat::Unknown));
    }
    let attachment = match root.get_mut("json_attachment") {
        None | Some(Value::Null) => Value::Null,
        Some(Value::String(text)) if text.is_empty() => Value::Null,
        Some(item) => {
            let data = reader.budget.unpack(item.take(), "json_attachment")?;
            if !data.is_object() {
                return Err(MessageContentError::WrongType("json_attachment"));
            }
            data
        }
    };
    if let Some(content) = root.get_mut("json_card") {
        root = reader.budget.unpack(content.take(), "json_card")?;
        if !root.is_object() {
            return Err(MessageContentError::WrongType("json_card"));
        }
    }
    let declared = schema(root.get("schema"))?;
    let kind = declared.or(hint).unwrap_or_else(|| {
        if root.get("body").is_some() {
            CardFormat::V2
        } else if root.get("header").is_some()
            || root.get("i18n_header").is_some()
            || root.get("i18n_elements").is_some()
            || root
                .get("elements")
                .and_then(Value::as_array)
                .and_then(|rows| rows.first())
                .is_some_and(Value::is_object)
        {
            CardFormat::V1
        } else {
            CardFormat::Simplified
        }
    });
    if show_document && kind != CardFormat::Unknown {
        let mut card = CardReader {
            reader,
            attachment: &attachment,
        };
        card.root(&root)?;
    }
    Ok(format(kind))
}

fn schema(value: Option<&Value>) -> Result<Option<CardFormat>, MessageContentError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(version)) => Ok(Some(match version.as_str() {
            "1.0" | "1" => CardFormat::V1,
            "2.0" | "2" => CardFormat::V2,
            _ => CardFormat::Unknown,
        })),
        Some(Value::Number(version)) => Ok(Some(match version.as_f64() {
            Some(1.0) => CardFormat::V1,
            Some(2.0) => CardFormat::V2,
            _ => CardFormat::Unknown,
        })),
        _ => Err(MessageContentError::WrongType("card_schema")),
    }
}

fn visible(item: &Value) -> bool {
    item.get("visible").and_then(Value::as_bool) != Some(false)
        && item.get("hidden").and_then(Value::as_bool) != Some(true)
}

// An absent mapping allows a document's own id or label to be used. A hidden
// mapping suppresses the reference, including that fallback.
fn visible_attachment<'a>(data: &'a Value, group: &str, key: &str) -> Option<&'a Value> {
    let entries = &data[group];
    let entry = &entries[key];
    (visible(data) && visible(entries) && visible(entry)).then_some(entry)
}

// An unknown tag may have a completely different property format. Keep the
// tag and original input without attempting to parse that private data.
enum Element {
    Text,
    Link,
    Mention,
    Person,
    People,
    Image,
    Images,
    Division,
    Container,
    Columns,
    Actions,
    Divider,
    Break,
    Label,
    Control,
    Table,
    Code,
    Everyone,
}

impl Element {
    fn from_tag(tag: &str) -> Option<Self> {
        Some(match tag {
            "text" | "plain_text" | "lark_md" | "markdown" | "markdown_v1" | "md" | "heading" => {
                Self::Text
            }
            "a" | "link" => Self::Link,
            "at" => Self::Mention,
            "person" | "avatar" | "person_v1" => Self::Person,
            "person_list" => Self::People,
            "img" | "image" => Self::Image,
            "img_combination" => Self::Images,
            "div" => Self::Division,
            "note"
            | "column"
            | "form"
            | "interactive_container"
            | "collapsible_panel"
            | "blockquote" => Self::Container,
            "column_set" => Self::Columns,
            "action" | "actions" => Self::Actions,
            "hr" => Self::Divider,
            "br" => Self::Break,
            "button" | "text_tag" | "checker" | "number_tag" => Self::Label,
            "input"
            | "select_static"
            | "multi_select_static"
            | "select_person"
            | "multi_select_person"
            | "date_picker"
            | "picker_time"
            | "picker_datetime"
            | "overflow"
            | "select_img" => Self::Control,
            "table" => Self::Table,
            "code" | "code_block" | "code_span" => Self::Code,
            "at_all" => Self::Everyone,
            _ => return None,
        })
    }
}

struct CardReader<'r, 'a> {
    reader: &'r mut Reader<'a>,
    attachment: &'r Value,
}

impl CardReader<'_, '_> {
    fn properties<'v>(&mut self, item: &'v Value) -> Result<Cow<'v, Value>, MessageContentError> {
        match item.get("property") {
            Some(value @ Value::Object(_)) => Ok(Cow::Borrowed(value)),
            Some(Value::String(encoded)) => {
                self.reader.budget.nested()?;
                let parsed = self.reader.budget.parse(encoded, "property")?;
                let value = self.reader.budget.unpack(parsed, "property")?;
                if !value.is_object() {
                    return Err(MessageContentError::WrongType("property"));
                }
                Ok(Cow::Owned(value))
            }
            None | Some(Value::Null) => Ok(Cow::Borrowed(item)),
            _ => Err(MessageContentError::WrongType("property")),
        }
    }

    fn root(&mut self, root: &Value) -> Result<(), MessageContentError> {
        if !visible(root) {
            return Ok(());
        }
        if let Some(header) = root
            .get("i18n_header")
            .and_then(|map| self.reader.localized(map))
            .or_else(|| root.get("header"))
        {
            self.header(header, 1)?;
        } else if let Some(title) = root.get("title") {
            self.title(title)?;
        }
        let body = root.get("body").unwrap_or(root);
        if !body.is_object() {
            return Err(MessageContentError::WrongType("body"));
        }
        if !visible(body) {
            return Ok(());
        }
        let props = self.properties(body)?;
        if !visible(&props) {
            return Ok(());
        }
        let elements = props
            .get("i18n_elements")
            .and_then(|map| self.reader.localized(map))
            .or_else(|| {
                props
                    .get("elements")
                    .filter(|rows| !rows.as_array().is_some_and(Vec::is_empty))
            })
            .or_else(|| body.get("elements"));
        if let Some(elements) = elements {
            self.elements(elements, 1, true)?;
        }
        Ok(())
    }

    fn header(&mut self, item: &Value, depth: usize) -> Result<(), MessageContentError> {
        if !visible(item) {
            return Ok(());
        }
        let props = self.properties(item)?;
        if !visible(&props) {
            return Ok(());
        }
        for field in ["title", "subtitle"] {
            if let Some(value) = props.get(field) {
                self.title(value)?;
            }
        }
        if let Some(values) = props
            .get("i18n_text_tag_list")
            .and_then(|map| self.reader.localized(map))
            .or_else(|| props.get("text_tag_list"))
            .or_else(|| props.get("textTagList"))
        {
            self.elements(values, depth, true)?;
        }
        Ok(())
    }

    fn title(&mut self, value: &Value) -> Result<(), MessageContentError> {
        if let Some(text) = self.label(value)?.filter(|s| !s.is_empty()) {
            self.reader.line()?;
            self.reader.push(ContentPart::Title(text))?;
        }
        Ok(())
    }

    // Only read a display label at a known location. Never recursively search
    // arbitrary objects for strings or follow a control's action payload.
    fn label(&mut self, value: &Value) -> Result<Option<String>, MessageContentError> {
        if let Some(text) = value.as_str() {
            return Ok(Some(text.to_owned()));
        }
        if !visible(value) {
            return Ok(None);
        }
        let prop = self.properties(value)?;
        if !visible(&prop) {
            return Ok(None);
        }
        Ok(self.text_value(&prop).map(str::to_owned))
    }

    fn text_value<'v>(&mut self, value: &'v Value) -> Option<&'v str> {
        value
            .get("i18n_content")
            .or_else(|| value.get("i18nContent"))
            .and_then(|map| self.reader.localized(map))
            .and_then(Value::as_str)
            .or_else(|| value.get("content").and_then(Value::as_str))
            .or_else(|| value.get("text").and_then(Value::as_str))
    }

    fn text_field(&mut self, item: &Value, name: &str) -> Result<(), MessageContentError> {
        if let Some(field) = item.get(name)
            && let Some(text) = self.label(field)?
        {
            self.reader.text(&text)?;
        }
        Ok(())
    }

    fn elements(
        &mut self,
        items: &Value,
        depth: usize,
        lines: bool,
    ) -> Result<(), MessageContentError> {
        self.reader.budget.check_depth(depth)?;
        for element in items
            .as_array()
            .ok_or(MessageContentError::WrongType("elements"))?
        {
            if lines {
                self.reader.line()?;
            }
            if element.is_array() {
                self.elements(element, depth + 1, false)?;
            } else {
                self.element(element, depth)?;
            }
        }
        Ok(())
    }

    fn element(&mut self, item: &Value, depth: usize) -> Result<(), MessageContentError> {
        self.reader.budget.check_depth(depth)?;
        if !visible(item) {
            return Ok(());
        }
        let Some(tag) = optional(item, "tag")? else {
            return Err(MessageContentError::Missing("tag"));
        };
        let Some(element) = Element::from_tag(tag) else {
            return self.reader.push(ContentPart::Unknown(tag.to_owned()));
        };
        let props = self.properties(item)?;
        let p = &*props;
        if !visible(p) {
            return Ok(());
        }
        match element {
            Element::Text => {
                if let Some(text) = self.text_value(p) {
                    post::inline(self.reader, text, !matches!(tag, "text" | "plain_text"))?;
                } else if let Some(children) = p.get("elements") {
                    self.elements(children, depth + 1, false)?;
                } else {
                    return Err(MessageContentError::Missing("content"));
                }
            }
            Element::Link => {
                if let Some(text) = self.text_value(p) {
                    if let Some(href) = optional(p, "href")?.or(optional(p, "url")?) {
                        self.reader.push(ContentPart::Link {
                            text: text.into(),
                            href: href.into(),
                        })?;
                    } else {
                        self.reader.text(text)?;
                    }
                }
            }
            Element::Mention => self.mention(p)?,
            Element::Everyone => self.reader.mention("@_all", Some("all"))?,
            Element::Person => {
                if let Some(id) = optional(p, "userID")?.or(optional(p, "user_id")?) {
                    self.person(id)?;
                }
            }
            Element::People => {
                if let Some(list) = array(p, "persons")? {
                    for person in list.iter().filter(|item| visible(item)) {
                        if let Some(id) = optional(person, "id")?.or(optional(person, "userID")?) {
                            self.person(id)?;
                        }
                    }
                }
            }
            Element::Image => self.image(p)?,
            Element::Images => {
                if let Some(images) = array(p, "img_list")?.or(array(p, "imgList")?) {
                    for image in images {
                        self.image(image)?;
                    }
                }
            }
            Element::Division => {
                self.text_field(p, "text")?;
                if let Some(fields) = array(p, "fields")? {
                    for field in fields {
                        if visible(field) {
                            self.reader.line()?;
                            self.text_field(field, "text")?;
                        }
                    }
                }
                if let Some(extra) = p.get("extra") {
                    self.element(extra, depth + 1)?;
                }
            }
            Element::Container => {
                if tag == "collapsible_panel"
                    && let Some(header) = p.get("header")
                {
                    self.header(header, depth + 1)?;
                }
                if let Some(children) = p.get("elements") {
                    self.elements(children, depth + 1, tag != "note")?;
                }
            }
            Element::Columns => {
                if let Some(columns) = p.get("columns") {
                    self.elements(columns, depth + 1, true)?;
                }
            }
            Element::Actions => {
                if let Some(actions) = p.get("actions") {
                    self.elements(actions, depth + 1, true)?;
                }
            }
            Element::Divider => self.reader.push(ContentPart::Divider)?,
            Element::Break => self.reader.line()?,
            Element::Label => self.text_field(p, "text")?,
            Element::Control => {
                self.text_field(p, "label")?;
                self.text_field(p, "placeholder")?;
                if let Some(options) = array(p, "options")? {
                    for option in options.iter().filter(|item| visible(item)) {
                        self.reader.line()?;
                        if let Some(text) = option.as_str() {
                            self.reader.text(text)?;
                        } else {
                            self.text_field(option, "text")?;
                        }
                    }
                }
            }
            Element::Table => self.table(p)?,
            Element::Code => {
                if let Some(text) = self.text_value(p).or(optional(p, "code")?) {
                    self.reader.push(ContentPart::Code {
                        text: text.to_owned(),
                        language: optional(p, "language")?.map(str::to_owned),
                    })?;
                }
            }
        }
        Ok(())
    }

    fn mention(&mut self, p: &Value) -> Result<(), MessageContentError> {
        let id = optional(p, "userID")?
            .or(optional(p, "user_id")?)
            .ok_or(MessageContentError::Missing("user_id"))?;
        let Some(user) = visible_attachment(self.attachment, "at_users", id) else {
            return Ok(());
        };
        let key = user
            .get("mention_key")
            .and_then(Value::as_str)
            .unwrap_or(id);
        let name = user
            .get("content")
            .and_then(Value::as_str)
            .or(optional(p, "user_name")?);
        self.reader.mention(key, name)
    }

    fn person(&mut self, id: &str) -> Result<(), MessageContentError> {
        if let Some(text) = visible_attachment(self.attachment, "persons", id)
            .and_then(|person| person.get("content"))
            .and_then(Value::as_str)
        {
            self.reader.text(text)?;
        }
        Ok(())
    }

    fn image(&mut self, p: &Value) -> Result<(), MessageContentError> {
        if !visible(p) {
            return Ok(());
        }
        let mapped_key = if let Some(id) = p.get("imageID").and_then(Value::as_str) {
            let Some(image) = visible_attachment(self.attachment, "images", id) else {
                return Ok(());
            };
            image.get("origin_key").and_then(Value::as_str)
        } else {
            None
        };
        if let Some(label) = p.get("title").or_else(|| p.get("alt"))
            && let Some(text) = self.label(label)?
        {
            self.reader.text(&text)?;
        }
        let key = optional(p, "img_key")?
            .or(optional(p, "image_key")?)
            .or(mapped_key);
        if let Some(key) = key {
            let key = key
                .parse()
                .map_err(|_| MessageContentError::Invalid("image_key"))?;
            self.reader
                .push(ContentPart::Attachment(Attachment::Image(key)))?;
        }
        Ok(())
    }

    fn table(&mut self, value: &Value) -> Result<(), MessageContentError> {
        let mut names = Vec::new();
        for column in array(value, "columns")?
            .unwrap_or_default()
            .iter()
            .filter(|column| visible(column))
        {
            if let Some(name) = optional(column, "name")? {
                names.push(name);
                if let Some(label) = column
                    .get("display_name")
                    .or_else(|| column.get("displayName"))
                    && let Some(text) = self.label(label)?
                {
                    self.reader.line()?;
                    self.reader.text(&text)?;
                }
            }
        }
        for row in array(value, "rows")?
            .unwrap_or_default()
            .iter()
            .filter(|row| visible(row))
        {
            for name in &names {
                // Sparse tables can have far more column lookups than JSON nodes.
                self.reader.budget.node()?;
                if let Some(cell) = row.get(*name)
                    && visible(cell)
                {
                    self.reader.line()?;
                    self.cell(cell.get("data").unwrap_or(cell))?;
                }
            }
        }
        Ok(())
    }

    fn cell(&mut self, value: &Value) -> Result<(), MessageContentError> {
        match value {
            Value::String(text) => self.reader.text(text)?,
            Value::Number(number) => self.reader.text(&number.to_string())?,
            Value::Bool(flag) => self.reader.text(if *flag { "true" } else { "false" })?,
            Value::Array(values) => {
                for item in values {
                    self.reader.budget.node()?;
                    if visible(item) {
                        self.text_field(item, "text")?;
                    }
                }
            }
            Value::Object(_) if visible(value) => self.text_field(value, "text")?,
            _ => {}
        }
        Ok(())
    }
}
