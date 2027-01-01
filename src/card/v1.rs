//! Typed Card JSON 1.0 composition.
//!
//! Card JSON 1.0 uses top-level elements and direct action fields. Use
//! [`crate::card::v2`] for a 2.0 body and behavior arrays.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{JsonValue, LarkError};

pub use super::{TemplateColor, ValidationDiagnostic};

/// A validation failure and a JSON Pointer into a Card JSON 1.0 document.
pub type CardValidationError = super::CardValidationError<ValidationError>;

/// Optional explicit discriminator for a Card JSON 1.0 document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SchemaVersion {
    /// The explicit 1.0 wire value. Omission also selects this version.
    #[serde(rename = "1.0")]
    V1,
}

/// Card JSON 1.0 root.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    /// Omit for the default Card JSON 1.0 format.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<SchemaVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<Config>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_link: Option<MultiUrl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<Header>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub elements: Vec<Element>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_elements: Option<BTreeMap<Locale, Vec<Element>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fallback: Option<Fallback>,
}

impl Card {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn config(mut self, config: Config) -> Self {
        self.config = Some(config);
        self
    }

    pub fn card_link(mut self, card_link: MultiUrl) -> Self {
        self.card_link = Some(card_link);
        self
    }

    pub fn header(mut self, header: Header) -> Self {
        self.header = Some(header);
        self
    }

    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }

    pub fn i18n_elements(mut self, elements: BTreeMap<Locale, Vec<Element>>) -> Self {
        self.i18n_elements = Some(elements);
        self
    }

    pub fn fallback(mut self, fallback: Fallback) -> Self {
        self.fallback = Some(fallback);
        self
    }

    pub fn to_json(&self) -> JsonValue {
        JsonValue::from_serializable(self).expect("Card JSON 1.0 is serializable")
    }
}

/// An immutable, validated Card JSON 1.0 document.
///
/// Clones share the card. Only [`Self::into_card`] returns an editable draft.
#[derive(Debug, Clone)]
pub struct CardDocument {
    card: Arc<Card>,
}

impl CardDocument {
    /// Validate and retain a draft for the supported card transports.
    pub fn new(card: Card) -> Result<Self, ValidationError> {
        card.validate()?;
        Ok(Self {
            card: Arc::new(card),
        })
    }

    /// Validate a draft while preserving the concrete location of a failure.
    pub fn new_with_diagnostic(card: Card) -> Result<Self, Box<CardValidationError>> {
        card.check()?;
        Ok(Self {
            card: Arc::new(card),
        })
    }

    /// Decode and validate dynamic input. The closest known JSON Pointer is
    /// returned for a schema mismatch, without echoing the original payload.
    pub fn from_json(value: JsonValue) -> Result<Self, Box<CardValidationError>> {
        if !value.is_object() {
            return Err(ValidationError::InvalidDocument.at(""));
        }
        if value.get("schema").is_some_and(|schema| schema != "1.0") {
            return Err(ValidationError::InvalidSchema.at("/schema"));
        }
        if value
            .get("config")
            .is_some_and(|config| !config.is_object())
        {
            return Err(ValidationError::InvalidDocument.at("/config"));
        }
        let error = ValidationError::InvalidDocument;
        let code = error.code();
        let card = super::diagnostic::decode(value, error, code)?;
        Self::new_with_diagnostic(card)
    }

    /// Inspect the validated Card JSON 1.0 document.
    pub fn card(&self) -> &Card {
        &self.card
    }

    /// Return to an editable draft, copying only if this document is shared.
    /// The draft must be validated again before sending.
    pub fn into_card(self) -> Card {
        Arc::unwrap_or_clone(self.card)
    }
}

impl Serialize for CardDocument {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.card().serialize(serializer)
    }
}

impl TryFrom<Card> for CardDocument {
    type Error = ValidationError;

    fn try_from(card: Card) -> Result<Self, Self::Error> {
        Self::new(card)
    }
}

/// Card JSON 1.0 configuration supported by the modern root.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_forward: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_multi: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mode: Option<WidthMode>,
    /// Deprecated by `width_mode`, retained for wire compatibility.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compact_width: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub use_custom_translation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_forward_interaction: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<CardStyle>,
}

impl Config {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enable_forward(mut self, enabled: bool) -> Self {
        self.enable_forward = Some(enabled);
        self
    }

    pub fn update_multi(mut self, enabled: bool) -> Self {
        self.update_multi = Some(enabled);
        self
    }

    pub fn width_mode(mut self, width_mode: WidthMode) -> Self {
        self.width_mode = Some(width_mode);
        self
    }

    pub fn compact_width(mut self, compact: bool) -> Self {
        self.compact_width = Some(compact);
        self
    }

    pub fn use_custom_translation(mut self, enabled: bool) -> Self {
        self.use_custom_translation = Some(enabled);
        self
    }

    pub fn enable_forward_interaction(mut self, enabled: bool) -> Self {
        self.enable_forward_interaction = Some(enabled);
        self
    }

    pub fn style(mut self, style: CardStyle) -> Self {
        self.style = Some(style);
        self
    }
}

/// Named font-size and color definitions available to Card JSON 1.0 elements.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardStyle {
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub text_size: BTreeMap<String, CustomTextSize>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub color: BTreeMap<String, CustomColor>,
}

impl CardStyle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text_size(mut self, name: impl Into<String>, size: CustomTextSize) -> Self {
        self.text_size.insert(name.into(), size);
        self
    }

    pub fn color(mut self, name: impl Into<String>, color: CustomColor) -> Self {
        self.color.insert(name.into(), color);
        self
    }
}

/// Desktop, mobile, and compatibility font-size token values.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomTextSize {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pc: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mobile: Option<String>,
}

impl CustomTextSize {
    pub fn new() -> Self {
        Default::default()
    }

    pub fn default(mut self, value: impl Into<String>) -> Self {
        self.default = Some(value.into());
        self
    }

    pub fn pc(mut self, value: impl Into<String>) -> Self {
        self.pc = Some(value.into());
        self
    }

    pub fn mobile(mut self, value: impl Into<String>) -> Self {
        self.mobile = Some(value.into());
        self
    }
}

/// Per-theme RGBA color definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomColor {
    pub light_mode: String,
    pub dark_mode: String,
}

impl CustomColor {
    pub fn new(light_mode: impl Into<String>, dark_mode: impl Into<String>) -> Self {
        Self {
            light_mode: light_mode.into(),
            dark_mode: dark_mode.into(),
        }
    }
}

/// Global Card JSON 1.0 fallback configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fallback {
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub trigger_conditions: Vec<FallbackCondition>,
}

impl Fallback {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn trigger_condition(mut self, condition: FallbackCondition) -> Self {
        self.trigger_conditions.push(condition);
        self
    }
}

/// One condition that triggers the client-wide fallback display.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum FallbackCondition {
    MinClientVersion(String),
    ElementTags(Vec<String>),
}

/// Width modes defined by Card JSON 1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidthMode {
    Default,
    Compact,
    Fill,
}

/// Platform-specific navigation target.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MultiUrl {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub android_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ios_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pc_url: Option<String>,
}

impl MultiUrl {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: Some(url.into()),
            ..Self::default()
        }
    }

    pub fn android_url(mut self, url: impl Into<String>) -> Self {
        self.android_url = Some(url.into());
        self
    }

    pub fn ios_url(mut self, url: impl Into<String>) -> Self {
        self.ios_url = Some(url.into());
        self
    }

    pub fn pc_url(mut self, url: impl Into<String>) -> Self {
        self.pc_url = Some(url.into());
        self
    }
}

/// Full Card JSON 1.0 header baseline.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<HeaderText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<HeaderText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<TemplateColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ud_icon: Option<UdIcon>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub text_tag_list: Vec<HeaderTag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_text_tag_list: Option<BTreeMap<Locale, Vec<HeaderTag>>>,
}

impl Header {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: Some(HeaderText::plain(title)),
            ..Self::default()
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(HeaderText::plain(subtitle));
        self
    }

    pub fn title_text(mut self, title: HeaderText) -> Self {
        self.title = Some(title);
        self
    }

    pub fn subtitle_text(mut self, subtitle: HeaderText) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    pub fn template(mut self, template: TemplateColor) -> Self {
        self.template = Some(template);
        self
    }

    pub fn icon(mut self, icon: HeaderIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn text_tag(mut self, text_tag: HeaderTag) -> Self {
        self.text_tag_list.push(text_tag);
        self
    }

    pub fn i18n_text_tag_list(mut self, tags: BTreeMap<Locale, Vec<HeaderTag>>) -> Self {
        self.i18n_text_tag_list = Some(tags);
        self
    }
}

/// Header text uses the `i18n` field defined for header title and subtitle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeaderText {
    pub tag: TextTag,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n: Option<BTreeMap<Locale, String>>,
}

impl HeaderText {
    pub fn plain(content: impl Into<String>) -> Self {
        Self {
            tag: TextTag::PlainText,
            content: content.into(),
            i18n: None,
        }
    }

    pub fn lark_md(content: impl Into<String>) -> Self {
        Self {
            tag: TextTag::LarkMd,
            content: content.into(),
            i18n: None,
        }
    }

    pub fn i18n(mut self, content: BTreeMap<Locale, String>) -> Self {
        self.i18n = Some(content);
        self
    }
}

/// A header icon is either a standard token or an uploaded image key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tag", rename_all = "snake_case")]
pub enum HeaderIcon {
    StandardIcon(StandardIcon),
    CustomIcon(CustomIcon),
}

impl HeaderIcon {
    pub fn standard(token: impl Into<String>) -> Self {
        Self::StandardIcon(StandardIcon::new(token))
    }

    pub fn custom(img_key: impl Into<String>) -> Self {
        Self::CustomIcon(CustomIcon::new(img_key))
    }
}

/// Standard icon token and optional semantic color.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StandardIcon {
    pub token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
}

impl StandardIcon {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            color: None,
            size: None,
        }
    }

    pub fn color(mut self, color: impl Into<Color>) -> Self {
        self.color = Some(color.into());
        self
    }

    pub fn size(mut self, size: impl Into<String>) -> Self {
        self.size = Some(size.into());
        self
    }
}

/// Uploaded icon reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomIcon {
    pub img_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
}

impl CustomIcon {
    pub fn new(img_key: impl Into<String>) -> Self {
        Self {
            img_key: img_key.into(),
            size: None,
        }
    }
}

/// A newer icon-library reference used by headers and person lists. Unlike a
/// `standard_icon`, this object intentionally has no `tag` member on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UdIcon {
    pub token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<IconStyle>,
}

impl UdIcon {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            style: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IconStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
}

/// Header suffix tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeaderTag {
    pub tag: HeaderTagKind,
    pub text: HeaderText,
    pub color: HeaderTagColor,
}

impl HeaderTag {
    pub fn new(text: impl Into<String>, color: HeaderTagColor) -> Self {
        Self {
            tag: HeaderTagKind::TextTag,
            text: HeaderText::plain(text),
            color,
        }
    }
}

/// The only Card JSON header-tag shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderTagKind {
    TextTag,
}

/// Documented semantic colors for header suffix tags and standard icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderTagColor {
    Neutral,
    Blue,
    Turquoise,
    Lime,
    Orange,
    Violet,
    Indigo,
    Wathet,
    Green,
    Yellow,
    Red,
    Purple,
    Carmine,
}

/// The documented palette, with an explicit escape hatch for custom style
/// tokens. Fixed palette values remain closed enum variants instead of
/// unchecked strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Color {
    Default,
    Transparent,
    White,
    Black,
    Grey,
    Neutral,
    Blue,
    Turquoise,
    Lime,
    Orange,
    Violet,
    Indigo,
    Wathet,
    Green,
    Yellow,
    Red,
    Purple,
    Carmine,
    Custom(String),
}

impl From<HeaderTagColor> for Color {
    fn from(color: HeaderTagColor) -> Self {
        match color {
            HeaderTagColor::Neutral => Self::Neutral,
            HeaderTagColor::Blue => Self::Blue,
            HeaderTagColor::Turquoise => Self::Turquoise,
            HeaderTagColor::Lime => Self::Lime,
            HeaderTagColor::Orange => Self::Orange,
            HeaderTagColor::Violet => Self::Violet,
            HeaderTagColor::Indigo => Self::Indigo,
            HeaderTagColor::Wathet => Self::Wathet,
            HeaderTagColor::Green => Self::Green,
            HeaderTagColor::Yellow => Self::Yellow,
            HeaderTagColor::Red => Self::Red,
            HeaderTagColor::Purple => Self::Purple,
            HeaderTagColor::Carmine => Self::Carmine,
        }
    }
}

impl Color {
    /// Reference a named color from [`CardStyle::color`].
    pub fn custom(token: impl Into<String>) -> Self {
        Self::Custom(token.into())
    }
}

impl Serialize for Color {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let value = match self {
            Self::Default => "default",
            Self::Transparent => "transparent",
            Self::White => "white",
            Self::Black => "black",
            Self::Grey => "grey",
            Self::Neutral => "neutral",
            Self::Blue => "blue",
            Self::Turquoise => "turquoise",
            Self::Lime => "lime",
            Self::Orange => "orange",
            Self::Violet => "violet",
            Self::Indigo => "indigo",
            Self::Wathet => "wathet",
            Self::Green => "green",
            Self::Yellow => "yellow",
            Self::Red => "red",
            Self::Purple => "purple",
            Self::Carmine => "carmine",
            Self::Custom(value) => value,
        };
        serializer.serialize_str(value)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(match value.as_str() {
            "default" => Self::Default,
            "transparent" => Self::Transparent,
            "white" => Self::White,
            "black" => Self::Black,
            "grey" => Self::Grey,
            "neutral" => Self::Neutral,
            "blue" => Self::Blue,
            "turquoise" => Self::Turquoise,
            "lime" => Self::Lime,
            "orange" => Self::Orange,
            "violet" => Self::Violet,
            "indigo" => Self::Indigo,
            "wathet" => Self::Wathet,
            "green" => Self::Green,
            "yellow" => Self::Yellow,
            "red" => Self::Red,
            "purple" => Self::Purple,
            "carmine" => Self::Carmine,
            _ => Self::Custom(value),
        })
    }
}

/// Locales documented for Card JSON 1.0 global and header localization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locale {
    ZhCn,
    EnUs,
    JaJp,
    ZhHk,
    ZhTw,
    IdId,
    ViVn,
    ThTh,
    PtBr,
    EsEs,
    KoKr,
    DeDe,
    FrFr,
    ItIt,
    RuRu,
    MsMy,
}

/// Card text object with a closed text tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub tag: TextTag,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_content: Option<BTreeMap<Locale, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<u32>,
}

impl Text {
    pub fn plain(content: impl Into<String>) -> Self {
        Self {
            tag: TextTag::PlainText,
            content: content.into(),
            i18n_content: None,
            text_size: None,
            text_color: None,
            text_align: None,
            lines: None,
        }
    }

    pub fn lark_md(content: impl Into<String>) -> Self {
        Self {
            tag: TextTag::LarkMd,
            content: content.into(),
            i18n_content: None,
            text_size: None,
            text_color: None,
            text_align: None,
            lines: None,
        }
    }

    pub fn i18n_content(mut self, content: BTreeMap<Locale, String>) -> Self {
        self.i18n_content = Some(content);
        self
    }

    pub fn text_size(mut self, size: impl Into<String>) -> Self {
        self.text_size = Some(size.into());
        self
    }

    pub fn text_color(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }

    pub fn text_align(mut self, alignment: TextAlign) -> Self {
        self.text_align = Some(alignment);
        self
    }

    pub fn lines(mut self, lines: u32) -> Self {
        self.lines = Some(lines);
        self
    }
}

/// Text tags supported by Card JSON 1.0 text objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextTag {
    PlainText,
    LarkMd,
}

/// Horizontal alignment shared by textual Card JSON 1.0 components.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// Card JSON 1.0 display elements implemented by the initial modern root.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)] // Inline variants keep Card JSON composition ergonomic.
#[serde(tag = "tag", rename_all = "snake_case")]
pub enum Element {
    Div(Div),
    Markdown(Markdown),
    #[serde(deserialize_with = "deserialize_divider")]
    Hr,
    Img(Image),
    ImgCombination(ImageCombination),
    Person(Person),
    PersonList(PersonList),
    Chart(Chart),
    Table(Table),
    Note(Note),
    ColumnSet(ColumnSet),
    InteractiveContainer(InteractiveContainer),
    CollapsiblePanel(CollapsiblePanel),
    Form(Form),
    Action(Action),
    Button(Button),
    Overflow(Overflow),
    SelectStatic(StaticSelect),
    MultiSelectStatic(MultiStaticSelect),
    SelectPerson(PersonSelect),
    MultiSelectPerson(MultiPersonSelect),
    DatePicker(DatePicker),
    PickerTime(TimePicker),
    PickerDatetime(DatetimePicker),
    Input(Input),
    SelectImg(ImageSelect),
    Checker(Checker),
}

// Serde's unit-variant visitor otherwise discards every field after the tag.
fn deserialize_divider<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<(), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Divider {}

    Divider::deserialize(deserializer).map(|_| ())
}

/// Ordinary text block.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Div {
    pub text: Text,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub fields: Vec<DivField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<Extra>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
}

impl Div {
    pub fn new(text: Text) -> Self {
        Self {
            text,
            fields: Vec::new(),
            extra: None,
            icon: None,
        }
    }

    pub fn field(mut self, field: DivField) -> Self {
        self.fields.push(field);
        self
    }

    pub fn extra(mut self, extra: Extra) -> Self {
        self.extra = Some(extra);
        self
    }

    pub fn icon(mut self, icon: HeaderIcon) -> Self {
        self.icon = Some(icon);
        self
    }
}

/// Secondary text field in a [`Div`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DivField {
    pub is_short: bool,
    pub text: Text,
}

impl DivField {
    pub fn new(text: Text) -> Self {
        Self {
            is_short: false,
            text,
        }
    }

    pub fn short(mut self, is_short: bool) -> Self {
        self.is_short = is_short;
        self
    }
}

/// Markdown block.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Markdown {
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<BTreeMap<String, MultiUrl>>,
}

impl Markdown {
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            text_size: None,
            text_align: None,
            icon: None,
            href: None,
        }
    }

    pub fn text_size(mut self, size: impl Into<String>) -> Self {
        self.text_size = Some(size.into());
        self
    }

    pub fn text_align(mut self, alignment: TextAlign) -> Self {
        self.text_align = Some(alignment);
        self
    }

    pub fn icon(mut self, icon: HeaderIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn href(mut self, href: BTreeMap<String, MultiUrl>) -> Self {
        self.href = Some(href);
        self
    }
}

/// Image display element.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    pub img_key: String,
    pub alt: Text,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_img_key: Option<BTreeMap<Locale, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_type: Option<ImageScale>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compact_width: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transparent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<LegacyImageMode>,
}

impl Image {
    pub fn new(img_key: impl Into<String>, alt: Text) -> Self {
        Self {
            img_key: img_key.into(),
            alt,
            i18n_img_key: None,
            title: None,
            corner_radius: None,
            scale_type: None,
            custom_width: None,
            compact_width: None,
            preview: None,
            size: None,
            transparent: None,
            mode: None,
        }
    }

    pub fn title(mut self, title: Text) -> Self {
        self.title = Some(title);
        self
    }

    pub fn i18n_img_key(mut self, keys: BTreeMap<Locale, String>) -> Self {
        self.i18n_img_key = Some(keys);
        self
    }

    pub fn scale_type(mut self, scale_type: ImageScale) -> Self {
        self.scale_type = Some(scale_type);
        self
    }

    pub fn custom_width(mut self, width: u32) -> Self {
        self.custom_width = Some(width);
        self
    }

    pub fn compact_width(mut self, compact: bool) -> Self {
        self.compact_width = Some(compact);
        self
    }

    pub fn preview(mut self, preview: bool) -> Self {
        self.preview = Some(preview);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyImageMode {
    CropCenter,
    FitHorizontal,
    Stretch,
    Large,
    Medium,
    Small,
    Tiny,
}

/// Modern image scaling modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageScale {
    CropCenter,
    CropTop,
    FitHorizontal,
}

/// VChart color themes documented by Lark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartColorTheme {
    Brand,
    Rainbow,
    Complementary,
    Converse,
    Primary,
}

/// Native VChart display element.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chart {
    pub chart_spec: JsonValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_theme: Option<ChartColorTheme>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
}

impl Chart {
    pub fn new(chart_spec: JsonValue) -> Self {
        Self {
            chart_spec,
            aspect_ratio: None,
            color_theme: None,
            preview: None,
            height: None,
        }
    }

    pub fn aspect_ratio(mut self, aspect_ratio: impl Into<String>) -> Self {
        self.aspect_ratio = Some(aspect_ratio.into());
        self
    }

    pub fn color_theme(mut self, color_theme: ChartColorTheme) -> Self {
        self.color_theme = Some(color_theme);
        self
    }

    pub fn preview(mut self, preview: bool) -> Self {
        self.preview = Some(preview);
        self
    }

    pub fn height(mut self, height: impl Into<String>) -> Self {
        self.height = Some(height.into());
        self
    }
}

/// A compact multi-image layout.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageCombination {
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub img_list: Vec<ImageReference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combination_mode: Option<ImageCombinationMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<String>,
}

impl ImageCombination {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn image(mut self, image: ImageReference) -> Self {
        self.img_list.push(image);
        self
    }
    pub fn combination_mode(mut self, mode: ImageCombinationMode) -> Self {
        self.combination_mode = Some(mode);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageCombinationMode {
    Double,
    Triple,
    Bisect,
    Trisect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageReference {
    pub img_key: String,
}
impl ImageReference {
    pub fn new(img_key: impl Into<String>) -> Self {
        Self {
            img_key: img_key.into(),
        }
    }
}

/// A person identity displayed by a card.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub user_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<PersonSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_avatar: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_name: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<PersonStyle>,
}

impl Person {
    pub fn new(user_id: impl Into<String>) -> Self {
        Self {
            user_id: user_id.into(),
            size: None,
            show_avatar: None,
            show_name: None,
            style: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonSize {
    ExtraSmall,
    Small,
    Medium,
    Large,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonStyle {
    Normal,
    Capsule,
}

/// A horizontal list of card users.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonList {
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub persons: Vec<PersonReference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_invalid_user_id: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_name: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_avatar: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<PersonSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ud_icon: Option<UdIcon>,
}

impl PersonList {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn person(mut self, person: PersonReference) -> Self {
        self.persons.push(person);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonReference {
    pub id: String,
}
impl PersonReference {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

/// A data table. Rows are intentionally JSON objects because their keys are
/// defined by the caller's [`TableColumn::name`] values.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_size: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_height: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header_style: Option<TableHeaderStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze_first_column: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub columns: Vec<TableColumn>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub rows: Vec<BTreeMap<String, JsonValue>>,
}

impl Table {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn column(mut self, column: TableColumn) -> Self {
        self.columns.push(column);
        self
    }
    pub fn row(mut self, row: BTreeMap<String, JsonValue>) -> Self {
        self.rows.push(row);
        self
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableHeaderStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<u32>,
}

impl TableHeaderStyle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text_color(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableColumn {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_align: Option<TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_type: Option<TableDataType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<NumberFormat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_format: Option<String>,
}

impl TableColumn {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            display_name: None,
            width: None,
            vertical_align: None,
            horizontal_align: None,
            data_type: None,
            format: None,
            date_format: None,
        }
    }
    pub fn data_type(mut self, value: TableDataType) -> Self {
        self.data_type = Some(value);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableDataType {
    Text,
    LarkMd,
    Options,
    Number,
    Persons,
    Date,
    Markdown,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumberFormat {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub precision: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub separator: Option<bool>,
}

/// Inline note content permits text and images only.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub elements: Vec<NoteElement>,
}

impl Note {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn element(mut self, element: NoteElement) -> Self {
        self.elements.push(element);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)] // `note` has a deliberately richer image form.
#[serde(tag = "tag")]
pub enum NoteElement {
    /// A note image includes its own `img` discriminator.
    #[serde(rename = "img")]
    Image(Image),
    /// The text object already carries its `plain_text` or `lark_md` tag.
    #[serde(untagged)]
    Text(Text),
}

/// Click action supported by display containers in Card JSON 1.0.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenUrl {
    pub multi_url: MultiUrl,
}

impl OpenUrl {
    pub fn new(multi_url: MultiUrl) -> Self {
        Self { multi_url }
    }
}

/// A responsive group of columns.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnSet {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_spacing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_align: Option<TextAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flex_mode: Option<ColumnFlexMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<OpenUrl>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub columns: Vec<Column>,
}

impl ColumnSet {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn column(mut self, column: Column) -> Self {
        self.columns.push(column);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnFlexMode {
    None,
    Stretch,
    Flow,
    Bisect,
    Trisect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerticalAlign {
    Top,
    Center,
    Bottom,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    /// The discriminator for a column inside a 1.0 column set.
    #[serde(default)]
    pub tag: ColumnTag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_spacing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<OpenUrl>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub elements: Vec<Element>,
}

/// The wire discriminator of a Card JSON 1.0 column.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnTag {
    /// A column in a column set.
    #[default]
    #[serde(rename = "column")]
    Column,
}

impl Column {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }
}

/// A card container whose contents have one shared link action.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractiveContainer {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_style: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_border: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<OpenUrl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub elements: Vec<Element>,
}

impl InteractiveContainer {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }
    pub fn action(mut self, action: OpenUrl) -> Self {
        self.action = Some(action);
        self
    }
}

/// A collapsible section. The header is a normal text object and the body is
/// a list of v1 card elements.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollapsiblePanel {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<CollapsiblePanelHeader>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<PanelBorder>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_spacing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub elements: Vec<Element>,
}

impl CollapsiblePanel {
    pub fn new(header: CollapsiblePanelHeader) -> Self {
        Self {
            header: Some(header),
            ..Self::default()
        }
    }
    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollapsiblePanelHeader {
    pub title: Text,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_position: Option<PanelIconPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_expanded_angle: Option<i16>,
}

impl CollapsiblePanelHeader {
    pub fn new(title: Text) -> Self {
        Self {
            title,
            background_color: None,
            vertical_align: None,
            padding: None,
            icon: None,
            icon_position: None,
            icon_expanded_angle: None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelIconPosition {
    Left,
    Right,
    FollowText,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PanelBorder {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<String>,
}

/// Collects a group of form controls for one callback submission.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Form {
    pub name: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub elements: Vec<Element>,
}

impl Form {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            elements: Vec::new(),
        }
    }
    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }
}

/// An action row, including all Card JSON 1.0 controls that can appear there.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub actions: Vec<ActionComponent>,
    /// The arrangement of actions in this row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<ActionLayout>,
}

impl Action {
    pub fn new() -> Self {
        Self::default()
    }
    /// Choose the layout of the 1.0 action row.
    pub fn layout(mut self, layout: ActionLayout) -> Self {
        self.layout = Some(layout);
        self
    }

    pub fn action(mut self, action: ActionComponent) -> Self {
        self.actions.push(action);
        self
    }
}

/// Layout options for Card JSON 1.0 action rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionLayout {
    /// Arrange two actions per row.
    Bisected,
    /// Arrange three actions per row.
    Trisection,
    /// Flow actions according to the available width.
    Flow,
}

/// Components permitted in an `action` block.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)] // Public action rows should not require Box wrappers.
#[serde(tag = "tag", rename_all = "snake_case")]
pub enum ActionComponent {
    Button(Button),
    Overflow(Overflow),
    SelectStatic(StaticSelect),
    MultiSelectStatic(MultiStaticSelect),
    SelectPerson(PersonSelect),
    MultiSelectPerson(MultiPersonSelect),
    DatePicker(DatePicker),
    PickerTime(TimePicker),
    PickerDatetime(DatetimePicker),
}

/// Components that may be placed in a `div.extra` slot.
pub type Extra = ActionComponent;

/// The confirmation dialog used by callback-capable controls.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confirm {
    pub title: Text,
    pub text: Text,
}

impl Confirm {
    pub fn new(title: Text, text: Text) -> Self {
        Self { title, text }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ButtonType {
    Default,
    Primary,
    Danger,
    Text,
    PrimaryText,
    DangerText,
    PrimaryFilled,
    DangerFilled,
    Laser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlSize {
    Tiny,
    Small,
    Medium,
    Large,
}

/// A direct URL or callback button. Card JSON 1.0 uses `url`, `multi_url`,
/// and `value` directly; it intentionally has no Card JSON 2.0 `behaviors`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    pub text: Text,
    #[serde(skip_serializing_if = "Option::is_none", rename = "type")]
    pub button_type: Option<ButtonType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<ControlSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_url: Option<MultiUrl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_type: Option<FormActionType>,
}

impl Button {
    pub fn new(text: Text) -> Self {
        Self {
            text,
            button_type: None,
            size: None,
            width: None,
            icon: None,
            disabled: None,
            disabled_tips: None,
            hover_tips: None,
            value: None,
            confirm: None,
            url: None,
            multi_url: None,
            name: None,
            required: None,
            action_type: None,
        }
    }
    pub fn button_type(mut self, value: ButtonType) -> Self {
        self.button_type = Some(value);
        self
    }
    /// Serialize v1 callback data as a string or object without interpreting strings as JSON.
    pub fn value_typed(self, value: &impl Serialize) -> Result<Self, LarkError> {
        let value = JsonValue::from_serializable(value)
            .map_err(|_| LarkError::CardSerialization { field: "value" })?;
        if !value.is_object() && !value.is_string() {
            return Err(LarkError::InvalidParameter {
                field: "value",
                requirement: "expected a string or an object",
            });
        }
        Ok(self.value(value))
    }

    pub fn value(mut self, value: JsonValue) -> Self {
        self.value = Some(value);
        self
    }
    pub fn url(mut self, value: impl Into<String>) -> Self {
        self.url = Some(value.into());
        self
    }
    pub fn multi_url(mut self, value: MultiUrl) -> Self {
        self.multi_url = Some(value);
        self
    }
    pub fn confirm(mut self, value: Confirm) -> Self {
        self.confirm = Some(value);
        self
    }
    pub fn name(mut self, value: impl Into<String>) -> Self {
        self.name = Some(value.into());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormActionType {
    Link,
    Request,
    Multi,
    FormSubmit,
    FormReset,
}

/// A selectable option shared by static selects and overflow controls.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectOption {
    pub text: Text,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_url: Option<MultiUrl>,
    #[serde(skip_serializing_if = "Option::is_none", rename = "type")]
    pub button_type: Option<ButtonType>,
}

impl SelectOption {
    pub fn new(text: Text, value: impl Into<String>) -> Self {
        Self {
            text,
            value: value.into(),
            url: None,
            multi_url: None,
            button_type: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Overflow {
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub options: Vec<SelectOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
}

impl Overflow {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn option(mut self, option: SelectOption) -> Self {
        self.options.push(option);
        self
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticSelect {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<Text>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub options: Vec<SelectOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_option: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
}

impl StaticSelect {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn option(mut self, option: SelectOption) -> Self {
        self.options.push(option);
        self
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MultiStaticSelect {
    #[serde(flatten)]
    pub select: StaticSelect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_values: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonSelect {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_option: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MultiPersonSelect {
    #[serde(flatten)]
    pub select: PersonSelect,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_values: Option<Vec<String>>,
}

/// Common fields of the three Card JSON 1.0 date/time pickers.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickerBase {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatePicker {
    #[serde(flatten)]
    pub base: PickerBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_date: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimePicker {
    #[serde(flatten)]
    pub base: PickerBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_time: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DatetimePicker {
    #[serde(flatten)]
    pub base: PickerBase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub initial_datetime: Option<String>,
}

/// A free-text input. It is an element because it may be displayed outside an
/// action row; `name` and `required` become meaningful inside a form.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multiline: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
}

impl Input {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageSelectStyle {
    Default,
    Laser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageSelectLayout {
    Stretch,
    Bisect,
    Trisect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageSelectOption {
    pub img_key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_tips: Option<Text>,
}

impl ImageSelectOption {
    pub fn new(img_key: impl Into<String>) -> Self {
        Self {
            img_key: img_key.into(),
            value: None,
            disabled: None,
            disabled_tips: None,
            hover_tips: None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageSelect {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<ImageSelectStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_select: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<ImageSelectLayout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_preview: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<JsonValue>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub options: Vec<ImageSelectOption>,
}

impl ImageSelect {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn option(mut self, option: ImageSelectOption) -> Self {
        self.options.push(option);
        self
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckerButtonArea {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pc_display_rule: Option<CheckerButtonDisplayRule>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub buttons: Vec<Button>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckerButtonDisplayRule {
    Always,
    OnHover,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckedStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_strikethrough: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
}

/// Checkbox-like task control. Unlike Card JSON 2.0 this v1 model exposes its
/// callback payload through `value` and does not serialize `behaviors`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checker {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overall_checkable: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button_area: Option<CheckerButtonArea>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_style: Option<CheckedStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<JsonValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_tips: Option<Text>,
}

/// Validation errors for constraints that cannot be represented by Rust types.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ValidationError {
    /// The JSON shape cannot be decoded as this version of the card schema.
    #[error("invalid Card JSON 1.0 document")]
    InvalidDocument,
    /// A v1 card may omit its schema or specify 1.0.
    #[error("expected Card JSON 1.0")]
    InvalidSchema,
    /// Direct callback values in 1.0 accept strings and objects.
    #[error("v1 callback value must be a string or an object")]
    InvalidCallbackValue,
    #[error("card_link needs url or all platform-specific URL fields")]
    InvalidCardLink,
    #[error("fallback.trigger_conditions must not be empty")]
    EmptyFallback,
    #[error("column_set.columns must not be empty")]
    EmptyColumns,
    #[error("action.actions must not be empty")]
    EmptyActionRow,
    #[error("form {name:?} must contain at least one element")]
    EmptyForm { name: String },
    #[error("select_img.options must not be empty")]
    EmptyImageSelect,
    #[error("img_combination.img_list must not be empty")]
    EmptyImageCombination,
    #[error("img_combination.combination_mode is required")]
    MissingImageCombinationMode,
    #[error("img_combination has too many images for its combination_mode")]
    InvalidImageCombinationCount,
    #[error("person.user_id must not be empty")]
    EmptyPersonId,
    #[error("person_list.persons must not be empty")]
    EmptyPersonList,
    #[error("collapsible_panel.header is required")]
    MissingPanelHeader,
    #[error("overflow.options must not be empty")]
    EmptyOverflow,
    #[error("select_static.options must not be empty")]
    EmptyStaticSelect,
    #[error("table.page_size {0} is outside 1..=10")]
    InvalidTablePageSize(u8),
    #[error("table.columns must not be empty")]
    TableHasNoColumns,
    #[error("table row {row} contains an undeclared column")]
    UnknownTableRowColumn {
        /// Zero-based index of the affected row.
        row: usize,
    },
}

impl ValidationError {
    /// A stable identifier for this Card JSON 1.0 validation rule.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidDocument => "invalid_document",
            Self::InvalidSchema => "invalid_schema",
            Self::InvalidCallbackValue => "invalid_callback_value",
            Self::InvalidCardLink => "invalid_card_link",
            Self::EmptyFallback => "empty_fallback",
            Self::EmptyColumns => "empty_columns",
            Self::EmptyActionRow => "empty_action_row",
            Self::EmptyForm { .. } => "empty_form",
            Self::EmptyImageSelect => "empty_image_select",
            Self::EmptyImageCombination => "empty_image_combination",
            Self::MissingImageCombinationMode => "missing_image_combination_mode",
            Self::InvalidImageCombinationCount => "invalid_image_combination_count",
            Self::EmptyPersonId => "empty_person_id",
            Self::EmptyPersonList => "empty_person_list",
            Self::MissingPanelHeader => "missing_panel_header",
            Self::EmptyOverflow => "empty_overflow",
            Self::EmptyStaticSelect => "empty_static_select",
            Self::InvalidTablePageSize(_) => "invalid_table_page_size",
            Self::TableHasNoColumns => "table_has_no_columns",
            Self::UnknownTableRowColumn { .. } => "unknown_table_row_column",
        }
    }

    fn at(self, path: &str) -> Box<CardValidationError> {
        let code = self.code();
        CardValidationError::at(self, code, path.to_owned())
    }

    fn location(self) -> Box<CardValidationError> {
        let field = match self {
            Self::EmptyActionRow => "/actions",
            Self::EmptyColumns | Self::TableHasNoColumns => "/columns",
            Self::EmptyForm { .. } => "/elements",
            Self::EmptyImageCombination | Self::InvalidImageCombinationCount => "/img_list",
            Self::MissingImageCombinationMode => "/combination_mode",
            Self::EmptyPersonId => "/user_id",
            Self::EmptyPersonList => "/persons",
            Self::MissingPanelHeader => "/header",
            Self::EmptyImageSelect | Self::EmptyOverflow | Self::EmptyStaticSelect => "/options",
            Self::InvalidTablePageSize(_) => "/page_size",
            Self::UnknownTableRowColumn { row } => return self.at(&format!("/rows/{row}")),
            Self::InvalidCallbackValue => "/value",
            _ => "",
        };
        self.at(field)
    }
}

impl Card {
    /// Check Card JSON 1.0 cross-field constraints.
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.check().map_err(|failure| failure.error)
    }

    /// Return a stable code and a pointer to the invalid field.
    pub fn validate_with_diagnostic(&self) -> Result<(), ValidationDiagnostic> {
        self.check().map_err(|failure| failure.diagnostic)
    }

    fn check(&self) -> Result<(), Box<CardValidationError>> {
        if self.card_link.as_ref().is_some_and(|link| {
            !super::valid_link(
                link.url.as_deref(),
                link.android_url.as_deref(),
                link.ios_url.as_deref(),
                link.pc_url.as_deref(),
            )
        }) {
            return Err(ValidationError::InvalidCardLink.at("/card_link"));
        }
        if self
            .fallback
            .as_ref()
            .is_some_and(|fallback| fallback.trigger_conditions.is_empty())
        {
            return Err(ValidationError::EmptyFallback.at("/fallback/trigger_conditions"));
        }
        check_elements(&self.elements)?;
        if let Some(localized) = &self.i18n_elements {
            for (locale, elements) in localized {
                check_elements(elements).map_err(|mut failure| {
                    let locale = super::diagnostic::locale_name(locale);
                    failure.diagnostic.path = failure.diagnostic.path.replacen(
                        "/elements",
                        &format!("/i18n_elements/{locale}"),
                        1,
                    );
                    failure
                })?;
            }
        }
        Ok(())
    }
}

fn check_elements(elements: &[Element]) -> Result<(), Box<CardValidationError>> {
    for (index, element) in elements.iter().enumerate() {
        check_element(element)
            .map_err(|failure| failure.prefixed(&format!("/elements/{index}")))?;
    }
    Ok(())
}

fn check_element(element: &Element) -> Result<(), Box<CardValidationError>> {
    match element {
        Element::ColumnSet(set) => {
            if set.columns.is_empty() {
                return Err(ValidationError::EmptyColumns.location());
            }
            for (index, column) in set.columns.iter().enumerate() {
                check_elements(&column.elements)
                    .map_err(|failure| failure.prefixed(&format!("/columns/{index}")))?;
            }
            Ok(())
        }
        Element::InteractiveContainer(container) => check_elements(&container.elements),
        Element::CollapsiblePanel(panel) if panel.header.is_none() => {
            Err(ValidationError::MissingPanelHeader.location())
        }
        Element::CollapsiblePanel(panel) => check_elements(&panel.elements),
        Element::Form(form) if form.elements.is_empty() => Err(ValidationError::EmptyForm {
            name: form.name.clone(),
        }
        .location()),
        Element::Form(form) => check_elements(&form.elements),
        Element::Action(action) => {
            if action.actions.is_empty() {
                return Err(ValidationError::EmptyActionRow.location());
            }
            for (index, action) in action.actions.iter().enumerate() {
                validate_action(action)
                    .map_err(|error| error.location().prefixed(&format!("/actions/{index}")))?;
            }
            Ok(())
        }
        Element::Div(div) => div
            .extra
            .as_ref()
            .map_or(Ok(()), validate_action)
            .map_err(|error| error.location().prefixed("/extra")),
        _ => validate_leaf(element).map_err(ValidationError::location),
    }
}

fn validate_leaf(element: &Element) -> Result<(), ValidationError> {
    let value = match element {
        Element::SelectImg(select) if select.options.is_empty() => {
            return Err(ValidationError::EmptyImageSelect);
        }
        Element::ImgCombination(combination) => return validate_image_combination(combination),
        Element::Person(person) if person.user_id.trim().is_empty() => {
            return Err(ValidationError::EmptyPersonId);
        }
        Element::PersonList(list) if list.persons.is_empty() => {
            return Err(ValidationError::EmptyPersonList);
        }
        Element::Overflow(overflow) if overflow.options.is_empty() => {
            return Err(ValidationError::EmptyOverflow);
        }
        Element::SelectStatic(select) if select.options.is_empty() => {
            return Err(ValidationError::EmptyStaticSelect);
        }
        Element::MultiSelectStatic(select) if select.select.options.is_empty() => {
            return Err(ValidationError::EmptyStaticSelect);
        }
        Element::Table(table) => return validate_table(table),
        Element::Button(button) => &button.value,
        Element::Overflow(overflow) => &overflow.value,
        Element::SelectStatic(select) => &select.value,
        Element::MultiSelectStatic(select) => &select.select.value,
        Element::SelectPerson(select) => &select.value,
        Element::MultiSelectPerson(select) => &select.select.value,
        Element::DatePicker(picker) => &picker.base.value,
        Element::PickerTime(picker) => &picker.base.value,
        Element::PickerDatetime(picker) => &picker.base.value,
        Element::Input(input) => &input.value,
        Element::SelectImg(select) => &select.value,
        Element::Checker(checker) => &checker.value,
        _ => return Ok(()),
    };
    validate_callback(value.as_ref())
}

fn validate_callback(value: Option<&JsonValue>) -> Result<(), ValidationError> {
    if value.is_some_and(|value| !value.is_string() && !value.is_object()) {
        return Err(ValidationError::InvalidCallbackValue);
    }
    Ok(())
}

fn validate_image_combination(combination: &ImageCombination) -> Result<(), ValidationError> {
    if combination.img_list.is_empty() {
        return Err(ValidationError::EmptyImageCombination);
    }
    let Some(mode) = combination.combination_mode else {
        return Err(ValidationError::MissingImageCombinationMode);
    };
    let maximum = match mode {
        ImageCombinationMode::Double => 2,
        ImageCombinationMode::Triple => 3,
        ImageCombinationMode::Bisect => 6,
        ImageCombinationMode::Trisect => 9,
    };
    if combination.img_list.len() > maximum {
        return Err(ValidationError::InvalidImageCombinationCount);
    }
    Ok(())
}

fn validate_action(action: &ActionComponent) -> Result<(), ValidationError> {
    match action {
        ActionComponent::Overflow(overflow) if overflow.options.is_empty() => {
            Err(ValidationError::EmptyOverflow)
        }
        ActionComponent::SelectStatic(select) if select.options.is_empty() => {
            Err(ValidationError::EmptyStaticSelect)
        }
        ActionComponent::MultiSelectStatic(select) if select.select.options.is_empty() => {
            Err(ValidationError::EmptyStaticSelect)
        }
        ActionComponent::Button(button) => validate_callback(button.value.as_ref()),
        ActionComponent::Overflow(overflow) => validate_callback(overflow.value.as_ref()),
        ActionComponent::SelectStatic(select) => validate_callback(select.value.as_ref()),
        ActionComponent::MultiSelectStatic(select) => {
            validate_callback(select.select.value.as_ref())
        }
        ActionComponent::SelectPerson(select) => validate_callback(select.value.as_ref()),
        ActionComponent::MultiSelectPerson(select) => {
            validate_callback(select.select.value.as_ref())
        }
        ActionComponent::DatePicker(picker) => validate_callback(picker.base.value.as_ref()),
        ActionComponent::PickerTime(picker) => validate_callback(picker.base.value.as_ref()),
        ActionComponent::PickerDatetime(picker) => validate_callback(picker.base.value.as_ref()),
    }
}

fn validate_table(table: &Table) -> Result<(), ValidationError> {
    if table.columns.is_empty() {
        return Err(ValidationError::TableHasNoColumns);
    }
    if let Some(size) = table.page_size
        && !(1..=10).contains(&size)
    {
        return Err(ValidationError::InvalidTablePageSize(size));
    }
    for (index, row) in table.rows.iter().enumerate() {
        for name in row.keys() {
            if !table.columns.iter().any(|column| column.name == *name) {
                return Err(ValidationError::UnknownTableRowColumn { row: index });
            }
        }
    }
    Ok(())
}
