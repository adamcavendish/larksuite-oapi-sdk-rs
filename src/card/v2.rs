//! Typed Card JSON 2.0 composition.
//!
//! This version uses a `body.elements` root, shared cards, and globally
//! unique element identifiers. Use [`crate::card::v1`] for the 1.0 grammar.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{JsonValue, LarkError};

pub use super::v1::Color;
pub use super::{TemplateColor, ValidationDiagnostic};

/// A validation failure and a JSON Pointer into a Card JSON 2.0 document.
pub type CardValidationError = super::CardValidationError<ValidationError>;

/// A Card JSON 2.0 document.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub schema: SchemaVersion,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config: Option<Config>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_link: Option<MultiUrl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header: Option<Header>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<Body>,
}

impl Card {
    /// Start a Card JSON 2.0 document with its required schema discriminator.
    pub fn new() -> Self {
        Self {
            schema: SchemaVersion::V2,
            config: None,
            card_link: None,
            header: None,
            body: None,
        }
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

    pub fn body(mut self, body: Body) -> Self {
        self.body = Some(body);
        self
    }

    /// Check the Card JSON 2.0 root and component constraints before sending.
    pub fn validate(&self) -> Result<(), ValidationError> {
        self.check().map_err(|failure| failure.error)
    }

    /// Validate the card and return a machine-readable diagnostic on failure.
    pub fn validate_with_diagnostic(&self) -> Result<(), ValidationDiagnostic> {
        self.check().map_err(|failure| failure.diagnostic)
    }

    fn check(&self) -> Result<(), Box<CardValidationError>> {
        if self
            .config
            .as_ref()
            .is_none_or(|config| config.update_multi != Some(true))
        {
            return Err(ValidationError::V2RequiresSharedCard.at("/config/update_multi"));
        }
        if self.card_link.as_ref().is_some_and(|link| !link.is_valid()) {
            return Err(ValidationError::InvalidCardLink.at("/card_link"));
        }
        if self.config.as_ref().is_some_and(|config| {
            config.streaming_config.is_some() && config.streaming_mode != Some(true)
        }) {
            return Err(
                ValidationError::StreamingConfigRequiresStreamingMode.at("/config/streaming_mode")
            );
        }

        let mut state = ValidationState::default();
        if let Some(header) = &self.header {
            state.check_header(header)?;
        }
        let body = self
            .body
            .as_ref()
            .ok_or_else(|| ValidationError::MissingBody.at("/body"))?;
        validate_body(body).map_err(|error| {
            let field = layout_field(&error, body.horizontal_spacing.as_ref());
            error.at(format!("/body/{field}"))
        })?;
        state
            .check_elements(&body.elements, 0, false)
            .map_err(|error| error.prefixed("/body"))?;
        if state.tables > 5 {
            return Err(ValidationError::TooManyTables(state.tables).at("/body/elements"));
        }
        if state.elements > 200 {
            return Err(ValidationError::TooManyElements(state.elements).at("/body/elements"));
        }
        Ok(())
    }

    pub fn to_json(&self) -> JsonValue {
        JsonValue::from_serializable(self).expect("Card JSON 2.0 is serializable")
    }
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

/// An immutable, validated Card JSON 2.0 document.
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
        if value.get("schema").and_then(|schema| schema.as_str()) != Some("2.0") {
            return Err(ValidationError::InvalidSchema.at("/schema"));
        }
        if value
            .get("config")
            .is_some_and(|config| !config.is_object())
        {
            return Err(ValidationError::InvalidDocument.at("/config"));
        }
        if let Some(body) = value.get("body") {
            if !body.is_object() {
                return Err(ValidationError::InvalidDocument.at("/body"));
            }
            if body.get("elements").is_none() {
                return Err(ValidationError::MissingBody.at("/body/elements"));
            }
        }
        let error = ValidationError::InvalidDocument;
        let code = error.code();
        let card = super::diagnostic::decode(value, error, code)?;
        Self::new_with_diagnostic(card)
    }

    /// Inspect the validated Card JSON 2.0 document.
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

/// The only schema value produced by this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SchemaVersion {
    #[serde(rename = "2.0")]
    V2,
}

/// Global Card JSON 2.0 configuration.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub streaming_mode: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub streaming_config: Option<StreamingConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<Summary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locales: Option<Vec<Locale>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_forward: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_multi: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mode: Option<WidthMode>,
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

    pub fn streaming_mode(mut self, enabled: bool) -> Self {
        self.streaming_mode = Some(enabled);
        self
    }

    pub fn streaming_config(mut self, config: StreamingConfig) -> Self {
        self.streaming_config = Some(config);
        self
    }

    pub fn summary(mut self, summary: Summary) -> Self {
        self.summary = Some(summary);
        self
    }

    pub fn locales(mut self, locales: impl IntoIterator<Item = Locale>) -> Self {
        self.locales = Some(locales.into_iter().collect());
        self
    }

    pub fn enable_forward(mut self, enabled: bool) -> Self {
        self.enable_forward = Some(enabled);
        self
    }

    /// Set the only supported v2 update mode.
    pub fn update_multi(mut self) -> Self {
        self.update_multi = Some(true);
        self
    }

    pub fn width_mode(mut self, width_mode: WidthMode) -> Self {
        self.width_mode = Some(width_mode);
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StreamingConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_frequency_ms: Option<ClientValue<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_step: Option<ClientValue<u32>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub print_strategy: Option<StreamingPrintStrategy>,
}

impl StreamingConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn print_frequency_ms(mut self, value: ClientValue<u32>) -> Self {
        self.print_frequency_ms = Some(value);
        self
    }

    pub fn print_step(mut self, value: ClientValue<u32>) -> Self {
        self.print_step = Some(value);
        self
    }

    pub fn print_strategy(mut self, strategy: StreamingPrintStrategy) -> Self {
        self.print_strategy = Some(strategy);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientValue<T> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub android: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ios: Option<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pc: Option<T>,
}

impl<T> Default for ClientValue<T> {
    fn default() -> Self {
        Self {
            default: None,
            android: None,
            ios: None,
            pc: None,
        }
    }
}

impl<T> ClientValue<T> {
    pub fn new() -> Self {
        Default::default()
    }

    pub fn default(mut self, value: T) -> Self {
        self.default = Some(value);
        self
    }

    pub fn android(mut self, value: T) -> Self {
        self.android = Some(value);
        self
    }

    pub fn ios(mut self, value: T) -> Self {
        self.ios = Some(value);
        self
    }

    pub fn pc(mut self, value: T) -> Self {
        self.pc = Some(value);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamingPrintStrategy {
    Fast,
    Delay,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_content: Option<BTreeMap<Locale, String>>,
}

impl Summary {
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            i18n_content: None,
        }
    }

    pub fn i18n_content(mut self, content: BTreeMap<Locale, String>) -> Self {
        self.i18n_content = Some(content);
        self
    }
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidthMode {
    Compact,
    Default,
    Fill,
}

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
    fn is_valid(&self) -> bool {
        super::valid_link(
            self.url.as_deref(),
            self.android_url.as_deref(),
            self.ios_url.as_deref(),
            self.pc_url.as_deref(),
        )
    }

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    pub title: Text,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<TemplateColor>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub text_tag_list: Vec<HeaderTag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i18n_text_tag_list: Option<BTreeMap<Locale, Vec<HeaderTag>>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
}

impl Header {
    pub fn new(title: Text) -> Self {
        Self {
            title,
            subtitle: None,
            template: None,
            text_tag_list: Vec::new(),
            i18n_text_tag_list: None,
            icon: None,
            padding: None,
        }
    }

    pub fn subtitle(mut self, subtitle: Text) -> Self {
        self.subtitle = Some(subtitle);
        self
    }

    pub fn template(mut self, template: TemplateColor) -> Self {
        self.template = Some(template);
        self
    }

    pub fn text_tag(mut self, tag: HeaderTag) -> Self {
        self.text_tag_list.push(tag);
        self
    }

    pub fn i18n_text_tag_list(mut self, tags: BTreeMap<Locale, Vec<HeaderTag>>) -> Self {
        self.i18n_text_tag_list = Some(tags);
        self
    }

    pub fn icon(mut self, icon: HeaderIcon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn padding(mut self, padding: impl Into<String>) -> Self {
        self.padding = Some(padding.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    pub tag: TextTag,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<HorizontalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<u32>,
}

impl Text {
    pub fn plain(content: impl Into<String>) -> Self {
        Self {
            tag: TextTag::PlainText,
            content: content.into(),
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
            text_size: None,
            text_color: None,
            text_align: None,
            lines: None,
        }
    }

    pub fn text_size(mut self, size: impl Into<String>) -> Self {
        self.text_size = Some(size.into());
        self
    }
    pub fn text_color(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }
    pub fn text_align(mut self, align: HorizontalAlign) -> Self {
        self.text_align = Some(align);
        self
    }
    pub fn lines(mut self, lines: u32) -> Self {
        self.lines = Some(lines);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextTag {
    PlainText,
    LarkMd,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeaderTag {
    pub tag: HeaderTagKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub text: Text,
    pub color: HeaderTagColor,
}

impl HeaderTag {
    pub fn new(text: Text, color: HeaderTagColor) -> Self {
        Self {
            tag: HeaderTagKind::TextTag,
            element_id: None,
            text,
            color,
        }
    }

    pub fn element_id(mut self, element_id: impl Into<String>) -> Self {
        self.element_id = Some(element_id.into());
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderTagKind {
    TextTag,
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(tag = "tag", rename_all = "snake_case")]
pub enum HeaderIcon {
    StandardIcon {
        token: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        color: Option<HeaderTagColor>,
        #[serde(skip_serializing_if = "Option::is_none")]
        size: Option<String>,
    },
    CustomIcon {
        img_key: String,
    },
}

impl HeaderIcon {
    pub fn standard(token: impl Into<String>) -> Self {
        Self::StandardIcon {
            token: token.into(),
            color: None,
            size: None,
        }
    }
    pub fn custom(img_key: impl Into<String>) -> Self {
        Self::CustomIcon {
            img_key: img_key.into(),
        }
    }
    pub fn color(self, color: HeaderTagColor) -> Self {
        match self {
            Self::StandardIcon { token, size, .. } => Self::StandardIcon {
                token,
                color: Some(color),
                size,
            },
            custom => custom,
        }
    }
    pub fn size(self, size: impl Into<String>) -> Self {
        match self {
            Self::StandardIcon { token, color, .. } => Self::StandardIcon {
                token,
                color,
                size: Some(size.into()),
            },
            custom => custom,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_spacing: Option<Spacing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_spacing: Option<Spacing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_align: Option<HorizontalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    pub elements: Vec<Element>,
}

impl Body {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn direction(mut self, direction: Direction) -> Self {
        self.direction = Some(direction);
        self
    }
    pub fn padding(mut self, padding: impl Into<String>) -> Self {
        self.padding = Some(padding.into());
        self
    }
    pub fn horizontal_spacing(mut self, spacing: Spacing) -> Self {
        self.horizontal_spacing = Some(spacing);
        self
    }
    pub fn vertical_spacing(mut self, spacing: Spacing) -> Self {
        self.vertical_spacing = Some(spacing);
        self
    }
    pub fn horizontal_align(mut self, alignment: HorizontalAlign) -> Self {
        self.horizontal_align = Some(alignment);
        self
    }
    pub fn vertical_align(mut self, alignment: VerticalAlign) -> Self {
        self.vertical_align = Some(alignment);
        self
    }
    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Vertical,
    Horizontal,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spacing {
    Small,
    Medium,
    Large,
    ExtraLarge,
    Pixels(String),
}

impl Spacing {
    /// Construct a protocol-valid pixel spacing value.
    ///
    /// The public `Pixels(String)` variant remains for deserializing existing
    /// documents; new authored cards should prefer this constructor.
    pub fn pixels(value: u8) -> Result<Self, ValidationDiagnostic> {
        if value <= 99 {
            Ok(Self::Pixels(format!("{value}px")))
        } else {
            Err(ValidationDiagnostic::new(
                "invalid_spacing",
                "/horizontal_spacing",
                Some("spacing_pixels_must_be_between_0_and_99".to_string()),
                Some(vec!["0px through 99px".to_string()]),
            ))
        }
    }
}

/// A protocol-valid one-, two-, or four-value padding declaration.
///
/// Construct it with [`Padding::uniform`], [`Padding::symmetric`], or
/// [`Padding::sides`] and pass it to existing `padding(...)` builders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Padding(String);

impl Padding {
    pub fn uniform(value: u8) -> Result<Self, ValidationDiagnostic> {
        Self::from_values(&[value])
    }

    pub fn symmetric(vertical: u8, horizontal: u8) -> Result<Self, ValidationDiagnostic> {
        Self::from_values(&[vertical, horizontal])
    }

    pub fn sides(top: u8, right: u8, bottom: u8, left: u8) -> Result<Self, ValidationDiagnostic> {
        Self::from_values(&[top, right, bottom, left])
    }

    fn from_values(values: &[u8]) -> Result<Self, ValidationDiagnostic> {
        if values.iter().all(|value| *value <= 99) {
            Ok(Self(
                values
                    .iter()
                    .map(|value| format!("{value}px"))
                    .collect::<Vec<_>>()
                    .join(" "),
            ))
        } else {
            Err(ValidationDiagnostic::new(
                "invalid_padding",
                "/padding",
                Some("padding_pixels_must_be_between_0_and_99".to_string()),
                Some(vec!["0px through 99px".to_string()]),
            ))
        }
    }
}

impl From<Padding> for String {
    fn from(value: Padding) -> Self {
        value.0
    }
}

/// A protocol-valid one-, two-, or four-value margin declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Margin(String);

impl Margin {
    pub fn uniform(value: i16) -> Result<Self, ValidationDiagnostic> {
        Self::from_values(&[value])
    }

    pub fn symmetric(vertical: i16, horizontal: i16) -> Result<Self, ValidationDiagnostic> {
        Self::from_values(&[vertical, horizontal])
    }

    pub fn sides(
        top: i16,
        right: i16,
        bottom: i16,
        left: i16,
    ) -> Result<Self, ValidationDiagnostic> {
        Self::from_values(&[top, right, bottom, left])
    }

    fn from_values(values: &[i16]) -> Result<Self, ValidationDiagnostic> {
        if values.iter().all(|value| (-99..=99).contains(value)) {
            Ok(Self(
                values
                    .iter()
                    .map(|value| format!("{value}px"))
                    .collect::<Vec<_>>()
                    .join(" "),
            ))
        } else {
            Err(ValidationDiagnostic::new(
                "invalid_margin",
                "/margin",
                Some("margin_pixels_must_be_between_negative_99_and_99".to_string()),
                Some(vec!["-99px through 99px".to_string()]),
            ))
        }
    }
}

impl From<Margin> for String {
    fn from(value: Margin) -> Self {
        value.0
    }
}

impl Serialize for Spacing {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let value = match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::ExtraLarge => "extra_large",
            Self::Pixels(value) => value,
        };
        serializer.serialize_str(value)
    }
}

impl<'de> Deserialize<'de> for Spacing {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(match value.as_str() {
            "small" => Self::Small,
            "medium" => Self::Medium,
            "large" => Self::Large,
            "extra_large" => Self::ExtraLarge,
            _ => Self::Pixels(value),
        })
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HorizontalAlign {
    Left,
    Center,
    Right,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerticalAlign {
    Top,
    Center,
    Bottom,
}

/// Responsive layout mode for a Card JSON 2.0 column set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColumnFlexMode {
    None,
    Stretch,
    Flow,
    Bisect,
    Trisect,
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum Element {
    Div(Div),
    Markdown(Markdown),
    Img(Image),
    ImgCombination(ImageCombination),
    Person(Person),
    PersonList(PersonList),
    Chart(Chart),
    Table(Table),
    Hr(Hr),
    ColumnSet(ColumnSet),
    CollapsiblePanel(CollapsiblePanel),
    Form(Form),
    InteractiveContainer(InteractiveContainer),
    Button(Button),
    Input(Input),
    Overflow(Overflow),
    SelectStatic(StaticSelect),
    MultiSelectStatic(MultiStaticSelect),
    SelectPerson(PersonSelect),
    MultiSelectPerson(MultiPersonSelect),
    DatePicker(DatePicker),
    PickerTime(TimePicker),
    PickerDatetime(DatetimePicker),
    SelectImg(ImageSelect),
    Checker(Checker),
}

impl Element {
    fn validate_wire_fields(value: &serde_json::Value, tag: &str) -> Result<(), String> {
        let extra_fields: &[&str] = match tag {
            "overflow" => &["options"],
            "select_static" => &["options", "initial_option", "initial_index", "type"],
            "multi_select_static" => &["options", "selected_values", "type"],
            "select_person" => &["options", "initial_option", "type"],
            "multi_select_person" => &["options", "selected_values", "type"],
            "date_picker" => &["initial_date"],
            "picker_time" => &["initial_time"],
            "picker_datetime" => &["initial_datetime"],
            "select_img" => &[
                "options",
                "multi_select",
                "layout",
                "aspect_ratio",
                "can_preview",
                "value",
            ],
            "checker" => &[
                "checked",
                "text",
                "overall_checkable",
                "button_area",
                "checked_style",
                "padding",
            ],
            _ => return Ok(()),
        };
        const CONTROL_FIELDS: &[&str] = &[
            "tag",
            "element_id",
            "name",
            "required",
            "placeholder",
            "width",
            "disabled",
            "disabled_tips",
            "hover_tips",
            "behaviors",
            "confirm",
            "margin",
        ];

        let object = value
            .as_object()
            .ok_or_else(|| format!("component {tag:?} must be a JSON object"))?;
        if let Some(field) = object.keys().find(|field| {
            !CONTROL_FIELDS.contains(&field.as_str()) && !extra_fields.contains(&field.as_str())
        }) {
            return Err(format!("unknown field {field:?} for component {tag:?}"));
        }
        Ok(())
    }
}

impl<'de> Deserialize<'de> for Element {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = serde_json::Value::deserialize(deserializer)?;
        let tag = value
            .get("tag")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| serde::de::Error::missing_field("tag"))?;
        Self::validate_wire_fields(&value, tag).map_err(serde::de::Error::custom)?;
        let decode = |error: serde_json::Error| serde::de::Error::custom(error);
        match tag {
            "div" => serde_json::from_value(value).map(Self::Div).map_err(decode),
            "markdown" => serde_json::from_value(value)
                .map(Self::Markdown)
                .map_err(decode),
            "img" => serde_json::from_value(value).map(Self::Img).map_err(decode),
            "img_combination" => serde_json::from_value(value)
                .map(Self::ImgCombination)
                .map_err(decode),
            "person" => serde_json::from_value(value)
                .map(Self::Person)
                .map_err(decode),
            "person_list" => serde_json::from_value(value)
                .map(Self::PersonList)
                .map_err(decode),
            "chart" => serde_json::from_value(value)
                .map(Self::Chart)
                .map_err(decode),
            "table" => serde_json::from_value(value)
                .map(Self::Table)
                .map_err(decode),
            "hr" => serde_json::from_value(value).map(Self::Hr).map_err(decode),
            "column_set" => serde_json::from_value(value)
                .map(Self::ColumnSet)
                .map_err(decode),
            "form" => serde_json::from_value(value)
                .map(Self::Form)
                .map_err(decode),
            "collapsible_panel" => serde_json::from_value(value)
                .map(Self::CollapsiblePanel)
                .map_err(decode),
            "interactive_container" => serde_json::from_value(value)
                .map(Self::InteractiveContainer)
                .map_err(decode),
            "button" => serde_json::from_value(value)
                .map(Self::Button)
                .map_err(decode),
            "input" => serde_json::from_value(value)
                .map(Self::Input)
                .map_err(decode),
            "overflow" => serde_json::from_value(value)
                .map(Self::Overflow)
                .map_err(decode),
            "select_static" => serde_json::from_value(value)
                .map(Self::SelectStatic)
                .map_err(decode),
            "multi_select_static" => serde_json::from_value(value)
                .map(Self::MultiSelectStatic)
                .map_err(decode),
            "select_person" => serde_json::from_value(value)
                .map(Self::SelectPerson)
                .map_err(decode),
            "multi_select_person" => serde_json::from_value(value)
                .map(Self::MultiSelectPerson)
                .map_err(decode),
            "date_picker" => serde_json::from_value(value)
                .map(Self::DatePicker)
                .map_err(decode),
            "picker_time" => serde_json::from_value(value)
                .map(Self::PickerTime)
                .map_err(decode),
            "picker_datetime" => serde_json::from_value(value)
                .map(Self::PickerDatetime)
                .map_err(decode),
            "select_img" => serde_json::from_value(value)
                .map(Self::SelectImg)
                .map_err(decode),
            "checker" => serde_json::from_value(value)
                .map(Self::Checker)
                .map_err(decode),
            tag => Err(serde::de::Error::unknown_variant(
                tag,
                &[
                    "div",
                    "markdown",
                    "img",
                    "img_combination",
                    "person",
                    "person_list",
                    "chart",
                    "table",
                    "hr",
                    "column_set",
                    "form",
                    "collapsible_panel",
                    "interactive_container",
                    "button",
                    "input",
                    "overflow",
                    "select_static",
                    "multi_select_static",
                    "select_person",
                    "multi_select_person",
                    "date_picker",
                    "picker_time",
                    "picker_datetime",
                    "select_img",
                    "checker",
                ],
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Markdown {
    pub tag: MarkdownTag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<HorizontalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl Markdown {
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            tag: MarkdownTag::Markdown,
            element_id: None,
            content: content.into(),
            text_size: None,
            text_align: None,
            icon: None,
            margin: None,
        }
    }
    pub fn element_id(mut self, id: impl Into<String>) -> Self {
        self.element_id = Some(id.into());
        self
    }
    pub fn text_size(mut self, size: impl Into<String>) -> Self {
        self.text_size = Some(size.into());
        self
    }
    pub fn margin(mut self, margin: impl Into<String>) -> Self {
        self.margin = Some(margin.into());
        self
    }
    pub fn text_align(mut self, text_align: HorizontalAlign) -> Self {
        self.text_align = Some(text_align);
        self
    }
    pub fn icon(mut self, icon: HeaderIcon) -> Self {
        self.icon = Some(icon);
        self
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarkdownTag {
    #[serde(rename = "markdown")]
    Markdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnSet {
    pub tag: ColumnSetTag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flex_mode: Option<ColumnFlexMode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_spacing: Option<Spacing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_align: Option<HorizontalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_style: Option<BackgroundStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<NavigationAction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    pub columns: Vec<Column>,
}
impl ColumnSet {
    pub fn new() -> Self {
        Self {
            tag: ColumnSetTag::ColumnSet,
            element_id: None,
            flex_mode: None,
            horizontal_spacing: None,
            horizontal_align: None,
            background_style: None,
            action: None,
            margin: None,
            columns: Vec::new(),
        }
    }
    pub fn element_id(mut self, id: impl Into<String>) -> Self {
        self.element_id = Some(id.into());
        self
    }
    pub fn column(mut self, column: Column) -> Self {
        self.columns.push(column);
        self
    }
    pub fn flex_mode(mut self, flex_mode: ColumnFlexMode) -> Self {
        self.flex_mode = Some(flex_mode);
        self
    }

    /// Build the automatic-width branch of the column layout grammar.
    pub fn automatic(columns: impl IntoIterator<Item = AutoColumn>) -> Self {
        Self::new().with_columns(columns.into_iter().map(AutoColumn::into_column))
    }

    /// Build the fixed-width branch of the column layout grammar.
    ///
    /// This always emits the required `flex_mode: none`.
    pub fn fixed(columns: impl IntoIterator<Item = FixedColumn>) -> Self {
        Self::new()
            .flex_mode(ColumnFlexMode::None)
            .with_columns(columns.into_iter().map(FixedColumn::into_column))
    }

    /// Build the weighted-width branch of the column layout grammar.
    ///
    /// This always emits `flex_mode: none`, `width: weighted`, and a weight in
    /// the protocol's one-through-five range.
    pub fn weighted(columns: impl IntoIterator<Item = WeightedColumn>) -> Self {
        Self::new()
            .flex_mode(ColumnFlexMode::None)
            .with_columns(columns.into_iter().map(WeightedColumn::into_column))
    }

    /// Arrange buttons in equal-width columns, each filling its own column.
    pub fn equal_buttons(buttons: impl IntoIterator<Item = Button>) -> Self {
        Self::weighted(buttons.into_iter().map(|button| {
            WeightedColumn::new(ColumnWeight(1)).element(Element::Button(button.width("fill")))
        }))
    }

    fn with_columns(mut self, columns: impl IntoIterator<Item = Column>) -> Self {
        self.columns.extend(columns);
        self
    }
}
impl Default for ColumnSet {
    fn default() -> Self {
        Self::new()
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnSetTag {
    #[serde(rename = "column_set")]
    ColumnSet,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Column {
    pub tag: ColumnTag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<ColumnWidth>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_spacing: Option<Spacing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_spacing: Option<Spacing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_style: Option<BackgroundStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<NavigationAction>,
    #[serde(default)]
    pub elements: Vec<Element>,
}
impl Column {
    pub fn new() -> Self {
        Self {
            tag: ColumnTag::Column,
            width: None,
            weight: None,
            vertical_align: None,
            direction: None,
            horizontal_spacing: None,
            vertical_spacing: None,
            padding: None,
            margin: None,
            background_style: None,
            action: None,
            elements: Vec::new(),
        }
    }
    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }
    pub fn width(mut self, width: ColumnWidth) -> Self {
        self.width = Some(width);
        self
    }
    pub fn weight(mut self, weight: u8) -> Self {
        self.weight = Some(weight);
        self
    }
}
impl Default for Column {
    fn default() -> Self {
        Self::new()
    }
}

/// A column in the automatic-width layout branch.
#[derive(Debug, Clone)]
pub struct AutoColumn(Column);

impl AutoColumn {
    pub fn new() -> Self {
        Self(Column::new())
    }

    pub fn element(mut self, element: Element) -> Self {
        self.0.elements.push(element);
        self
    }

    fn into_column(self) -> Column {
        self.0
    }
}

impl Default for AutoColumn {
    fn default() -> Self {
        Self::new()
    }
}

/// A checked Card JSON 2.0 fixed column width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedColumnWidth(u16);

impl FixedColumnWidth {
    /// Accept a documented fixed width of 16 through 600 pixels.
    pub fn pixels(value: u16) -> Result<Self, ValidationDiagnostic> {
        if (16..=600).contains(&value) {
            Ok(Self(value))
        } else {
            Err(ValidationDiagnostic::new(
                "invalid_column_width",
                "/width",
                Some("column_width_pixels_must_be_between_16_and_600".to_string()),
                Some(vec!["16px through 600px".to_string()]),
            ))
        }
    }
}

/// A column in the fixed-width layout branch.
#[derive(Debug, Clone)]
pub struct FixedColumn(Column);

impl FixedColumn {
    pub fn new(width: FixedColumnWidth) -> Self {
        Self(Column::new().width(ColumnWidth::Pixels(format!("{}px", width.0))))
    }

    pub fn element(mut self, element: Element) -> Self {
        self.0.elements.push(element);
        self
    }

    fn into_column(self) -> Column {
        self.0
    }
}

/// A checked Card JSON 2.0 weighted column value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnWeight(u8);

impl ColumnWeight {
    /// Accept a documented relative weight of one through five.
    pub fn new(value: u8) -> Result<Self, ValidationDiagnostic> {
        if (1..=5).contains(&value) {
            Ok(Self(value))
        } else {
            Err(ValidationDiagnostic::new(
                "invalid_column_weight",
                "/weight",
                Some("column_weight_must_be_between_1_and_5".to_string()),
                Some((1..=5).map(|value| value.to_string()).collect()),
            ))
        }
    }
}

/// A column in the weighted-width layout branch.
#[derive(Debug, Clone)]
pub struct WeightedColumn(Column);

impl WeightedColumn {
    pub fn new(weight: ColumnWeight) -> Self {
        Self(Column::new().width(ColumnWidth::Weighted).weight(weight.0))
    }

    pub fn element(mut self, element: Element) -> Self {
        self.0.elements.push(element);
        self
    }

    fn into_column(self) -> Column {
        self.0
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnTag {
    #[serde(rename = "column")]
    Column,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ColumnWidth {
    Auto,
    Weighted,
    /// A documented fixed pixel width. Validate it with [`Card::validate`]
    /// before sending: Card JSON 2.0 accepts 16px through 600px.
    Pixels(String),
}

/// The document's fixed chart aspect-ratio vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartAspectRatio {
    #[serde(rename = "1:1")]
    OneToOne,
    #[serde(rename = "2:1")]
    TwoToOne,
    #[serde(rename = "4:3")]
    FourToThree,
    #[serde(rename = "16:9")]
    SixteenToNine,
}
impl Serialize for ColumnWidth {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(match self {
            Self::Auto => "auto",
            Self::Weighted => "weighted",
            Self::Pixels(value) => value,
        })
    }
}
impl<'de> Deserialize<'de> for ColumnWidth {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(match value.as_str() {
            "auto" => Self::Auto,
            "weighted" => Self::Weighted,
            _ => Self::Pixels(value),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Form {
    pub tag: FormTag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_spacing: Option<Spacing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_spacing: Option<Spacing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_align: Option<HorizontalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    #[serde(default)]
    pub elements: Vec<Element>,
}
impl Form {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            tag: FormTag::Form,
            element_id: None,
            name: name.into(),
            direction: None,
            horizontal_spacing: None,
            vertical_spacing: None,
            horizontal_align: None,
            vertical_align: None,
            padding: None,
            margin: None,
            elements: Vec::new(),
        }
    }
    pub fn element_id(mut self, id: impl Into<String>) -> Self {
        self.element_id = Some(id.into());
        self
    }
    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormTag {
    #[serde(rename = "form")]
    Form,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    pub tag: ButtonTag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Text>,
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
    pub confirm: Option<Confirm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form_action_type: Option<FormActionType>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub behaviors: Vec<Behavior>,
}
impl Button {
    pub fn new(text: Text) -> Self {
        Self {
            tag: ButtonTag::Button,
            element_id: None,
            text: Some(text),
            button_type: None,
            size: None,
            width: None,
            icon: None,
            disabled: None,
            disabled_tips: None,
            hover_tips: None,
            confirm: None,
            margin: None,
            name: None,
            form_action_type: None,
            behaviors: Vec::new(),
        }
    }
    pub fn element_id(mut self, id: impl Into<String>) -> Self {
        self.element_id = Some(id.into());
        self
    }
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
    /// Set `default`, `fill`, or a width of at least 100 pixels.
    pub fn width(mut self, width: impl Into<String>) -> Self {
        self.width = Some(width.into());
        self
    }

    pub fn form_action(mut self, action: FormActionType) -> Self {
        self.form_action_type = Some(action);
        self
    }
    pub fn behavior(mut self, behavior: Behavior) -> Self {
        self.behaviors.push(behavior);
        self
    }
    pub fn button_type(mut self, button_type: ButtonType) -> Self {
        self.button_type = Some(button_type);
        self
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ButtonTag {
    #[serde(rename = "button")]
    Button,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormActionType {
    Submit,
    Reset,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub tag: InputTag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_position: Option<LabelPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_type: Option<InputType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_resize: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_rows: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_icon: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_tips: Option<Text>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub behaviors: Vec<Behavior>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl Input {
    /// Select plain, multiline, or password entry.
    pub fn input_type(mut self, input_type: InputType) -> Self {
        self.input_type = Some(input_type);
        self
    }

    /// Accept from 1 to 1000 characters, checked during document validation.
    pub fn max_length(mut self, length: u32) -> Self {
        self.max_length = Some(length);
        self
    }

    pub fn behavior(mut self, behavior: Behavior) -> Self {
        self.behaviors.push(behavior);
        self
    }

    pub fn new(name: impl Into<String>) -> Self {
        Self::unnamed().name(name)
    }
    pub fn element_id(mut self, id: impl Into<String>) -> Self {
        self.element_id = Some(id.into());
        self
    }
    pub fn unnamed() -> Self {
        Self {
            tag: InputTag::Input,
            element_id: None,
            name: None,
            placeholder: None,
            label: None,
            label_position: None,
            required: None,
            default_value: None,
            input_type: None,
            rows: None,
            auto_resize: None,
            max_rows: None,
            max_length: None,
            show_icon: None,
            width: None,
            disabled: None,
            disabled_tips: None,
            hover_tips: None,
            behaviors: Vec::new(),
            confirm: None,
            margin: None,
        }
    }
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }
    pub fn required(mut self, required: bool) -> Self {
        self.required = Some(required);
        self
    }
    pub fn placeholder(mut self, placeholder: Text) -> Self {
        self.placeholder = Some(placeholder);
        self
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InputTag {
    #[serde(rename = "input")]
    Input,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LabelPosition {
    Top,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputType {
    Text,
    MultilineText,
    Password,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Behavior {
    Callback {
        value: JsonValue,
    },
    OpenUrl {
        default_url: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pc_url: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ios_url: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        android_url: Option<String>,
    },
}
impl Behavior {
    /// Serialize a callback object once. A string is valid on inbound
    /// callbacks, but the v2 authoring schema requires an object here.
    pub fn callback_typed(value: &impl Serialize) -> Result<Self, LarkError> {
        let value = JsonValue::from_serializable(value)
            .map_err(|_| LarkError::CardSerialization { field: "value" })?;
        if !value.is_object() {
            return Err(LarkError::InvalidParameter {
                field: "value",
                requirement: "expected an object",
            });
        }
        Ok(Self::callback(value))
    }

    /// Supply dynamic callback data. Document validation checks the object shape.
    pub fn callback(value: impl Into<JsonValue>) -> Self {
        Self::Callback {
            value: value.into(),
        }
    }
    pub fn open_url(default_url: impl Into<String>) -> Self {
        Self::OpenUrl {
            default_url: default_url.into(),
            pc_url: None,
            ios_url: None,
            android_url: None,
        }
    }
}

// Keep standalone deserialization as strict as the Element dispatcher.
mod tags {
    use serde::{Deserialize, Serialize};

    macro_rules! component_tags {
        ($($tag:ident),+ $(,)?) => {
            $(
                #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
                #[serde(rename_all = "snake_case")]
                pub(super) enum $tag {
                    $tag,
                }
            )+
        };
    }

    component_tags!(
        Div,
        Img,
        ImgCombination,
        Person,
        PersonList,
        Chart,
        Table,
        Hr,
        CollapsiblePanel,
        InteractiveContainer,
        Overflow,
        SelectStatic,
        MultiSelectStatic,
        SelectPerson,
        MultiSelectPerson,
        DatePicker,
        PickerTime,
        PickerDatetime,
        SelectImg,
        Checker,
    );
}

/// A labelled text field used by [`Div`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextField {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_short: Option<bool>,
    pub text: Text,
}

impl TextField {
    pub fn new(text: Text) -> Self {
        Self {
            is_short: None,
            text,
        }
    }
    pub fn short(mut self, is_short: bool) -> Self {
        self.is_short = Some(is_short);
        self
    }
}

/// A regular text component with optional icon and label/value fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Div {
    tag: tags::Div,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<Text>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub fields: Vec<TextField>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}

impl Div {
    pub fn new(text: Text) -> Self {
        Self {
            tag: tags::Div::Div,
            element_id: None,
            text: Some(text),
            fields: Vec::new(),
            icon: None,
            width: None,
            margin: None,
        }
    }
    pub fn element_id(mut self, id: impl Into<String>) -> Self {
        self.element_id = Some(id.into());
        self
    }
    pub fn field(mut self, field: TextField) -> Self {
        self.fields.push(field);
        self
    }
    pub fn icon(mut self, icon: HeaderIcon) -> Self {
        self.icon = Some(icon);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    tag: tags::Img,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub img_key: String,
    pub alt: Text,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale_type: Option<ImageScale>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transparent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl Image {
    pub fn new(img_key: impl Into<String>, alt: Text) -> Self {
        Self {
            tag: tags::Img::Img,
            element_id: None,
            img_key: img_key.into(),
            alt,
            title: None,
            scale_type: None,
            size: None,
            corner_radius: None,
            transparent: None,
            preview: None,
            margin: None,
        }
    }
    pub fn element_id(mut self, id: impl Into<String>) -> Self {
        self.element_id = Some(id.into());
        self
    }
    pub fn scale_type(mut self, value: ImageScale) -> Self {
        self.scale_type = Some(value);
        self
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageScale {
    CropCenter,
    CropTop,
    FitHorizontal,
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
pub struct ImageCombination {
    tag: tags::ImgCombination,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub combination_mode: ImageCombinationMode,
    pub img_list: Vec<ImageReference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combination_transparent: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl ImageCombination {
    pub fn new(mode: ImageCombinationMode) -> Self {
        Self {
            tag: tags::ImgCombination::ImgCombination,
            element_id: None,
            combination_mode: mode,
            img_list: Vec::new(),
            combination_transparent: None,
            corner_radius: None,
            margin: None,
        }
    }
    pub fn image(mut self, image: ImageReference) -> Self {
        self.img_list.push(image);
        self
    }
    pub fn element_id(mut self, id: impl Into<String>) -> Self {
        self.element_id = Some(id.into());
        self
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
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    tag: tags::Person,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub user_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<PersonSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_avatar: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_name: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<PersonStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl Person {
    pub fn new(user_id: impl Into<String>) -> Self {
        Self {
            tag: tags::Person::Person,
            element_id: None,
            user_id: user_id.into(),
            size: None,
            show_avatar: None,
            show_name: None,
            style: None,
            margin: None,
        }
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
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonList {
    tag: tags::PersonList,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub persons: Vec<PersonReference>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_name: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_avatar: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<PersonSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_invalid_user_id: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ud_icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl PersonList {
    pub fn new() -> Self {
        Self {
            tag: tags::PersonList::PersonList,
            element_id: None,
            persons: Vec::new(),
            show_name: None,
            show_avatar: None,
            size: None,
            lines: None,
            drop_invalid_user_id: None,
            icon: None,
            ud_icon: None,
            margin: None,
        }
    }
    pub fn person(mut self, person: PersonReference) -> Self {
        self.persons.push(person);
        self
    }
}
impl Default for PersonList {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChartColorTheme {
    Brand,
    Rainbow,
    Complementary,
    Converse,
    Primary,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chart {
    tag: tags::Chart,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub chart_spec: JsonValue,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<ChartAspectRatio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_theme: Option<ChartColorTheme>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl Chart {
    pub fn new(chart_spec: JsonValue) -> Self {
        Self {
            tag: tags::Chart::Chart,
            element_id: None,
            chart_spec,
            aspect_ratio: None,
            color_theme: None,
            height: None,
            preview: None,
            margin: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableDataType {
    Text,
    LarkMd,
    Number,
    Options,
    Persons,
    Date,
    Markdown,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableColumn {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_type: Option<TableDataType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_align: Option<HorizontalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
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
            data_type: None,
            width: None,
            horizontal_align: None,
            vertical_align: None,
            format: None,
            date_format: None,
        }
    }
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
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableHeaderStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<HorizontalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_style: Option<TableHeaderBackground>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lines: Option<u32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TableHeaderBackground {
    Grey,
    None,
}

/// The documented table row-height options, with a pixel escape hatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableRowHeight {
    Low,
    Middle,
    High,
    Auto,
    Pixels(String),
}

impl Serialize for TableRowHeight {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(match self {
            Self::Low => "low",
            Self::Middle => "middle",
            Self::High => "high",
            Self::Auto => "auto",
            Self::Pixels(value) => value,
        })
    }
}

impl<'de> Deserialize<'de> for TableRowHeight {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Ok(match value.as_str() {
            "low" => Self::Low,
            "middle" => Self::Middle,
            "high" => Self::High,
            "auto" => Self::Auto,
            _ => Self::Pixels(value),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Table {
    tag: tags::Table,
    pub columns: Vec<TableColumn>,
    pub rows: Vec<BTreeMap<String, JsonValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_size: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_height: Option<TableRowHeight>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_max_height: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze_first_column: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub header_style: Option<TableHeaderStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl Table {
    pub fn new() -> Self {
        Self {
            tag: tags::Table::Table,
            columns: Vec::new(),
            rows: Vec::new(),
            page_size: None,
            row_height: None,
            row_max_height: None,
            freeze_first_column: None,
            header_style: None,
            margin: None,
        }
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
impl Default for Table {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hr {
    tag: tags::Hr,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl Hr {
    pub fn new() -> Self {
        Self {
            tag: tags::Hr::Hr,
            element_id: None,
            margin: None,
        }
    }
}
impl Default for Hr {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollapsiblePanelHeader {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<PanelHeaderWidth>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_position: Option<IconPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon_expanded_angle: Option<PanelIconExpandedAngle>,
}
impl CollapsiblePanelHeader {
    pub fn new(title: Text) -> Self {
        Self {
            title: Some(title),
            background_color: None,
            width: None,
            vertical_align: None,
            icon: None,
            icon_position: None,
            icon_expanded_angle: None,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelHeaderWidth {
    Fill,
    Auto,
    AutoWhenFold,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconPosition {
    Left,
    Right,
    FollowText,
}

/// The only rotation angles supported by a collapsible-panel header icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PanelIconExpandedAngle {
    #[serde(rename = "-180")]
    NegativeOneEighty,
    #[serde(rename = "-90")]
    NegativeNinety,
    #[serde(rename = "90")]
    Ninety,
    #[serde(rename = "180")]
    OneEighty,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CollapsiblePanel {
    tag: tags::CollapsiblePanel,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub header: CollapsiblePanelHeader,
    #[serde(default)]
    pub elements: Vec<Element>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<Border>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_spacing: Option<Spacing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_spacing: Option<Spacing>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
impl CollapsiblePanel {
    /// Choose whether clients initially show the panel contents.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    /// Identify this panel for CardKit mutations.
    pub fn element_id(mut self, id: impl Into<String>) -> Self {
        self.element_id = Some(id.into());
        self
    }

    pub fn new(header: CollapsiblePanelHeader) -> Self {
        Self {
            tag: tags::CollapsiblePanel::CollapsiblePanel,
            element_id: None,
            header,
            elements: Vec::new(),
            expanded: None,
            background_color: None,
            border: None,
            direction: None,
            vertical_spacing: None,
            horizontal_spacing: None,
            padding: None,
            margin: None,
        }
    }
    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Border {
    pub color: Color,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<String>,
}

/// A column or column-set click target.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavigationAction {
    pub multi_url: MultiUrl,
}

impl NavigationAction {
    pub fn new(multi_url: MultiUrl) -> Self {
        Self { multi_url }
    }
}

impl Border {
    pub fn new(color: Color) -> Self {
        Self {
            color,
            corner_radius: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractiveContainer {
    tag: tags::InteractiveContainer,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    pub elements: Vec<Element>,
    pub behaviors: Vec<Behavior>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub direction: Option<Direction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horizontal_align: Option<HorizontalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_style: Option<BackgroundStyle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_border: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_color: Option<Color>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub padding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
}
impl InteractiveContainer {
    pub fn new(behavior: Behavior) -> Self {
        Self {
            tag: tags::InteractiveContainer::InteractiveContainer,
            element_id: None,
            elements: Vec::new(),
            behaviors: vec![behavior],
            width: None,
            height: None,
            direction: None,
            horizontal_align: None,
            vertical_align: None,
            background_style: None,
            has_border: None,
            border_color: None,
            corner_radius: None,
            padding: None,
            margin: None,
            disabled: None,
            disabled_tips: None,
            hover_tips: None,
            confirm: None,
        }
    }
    pub fn element(mut self, element: Element) -> Self {
        self.elements.push(element);
        self
    }
    pub fn behavior(mut self, behavior: Behavior) -> Self {
        self.behaviors.push(behavior);
        self
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundStyle {
    Default,
    Laser,
    Color(Color),
    Rgba(String),
}
impl Serialize for BackgroundStyle {
    fn serialize<S>(&self, s: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            Self::Default => s.serialize_str("default"),
            Self::Laser => s.serialize_str("laser"),
            Self::Color(v) => v.serialize(s),
            Self::Rgba(v) => s.serialize_str(v),
        }
    }
}
impl<'de> Deserialize<'de> for BackgroundStyle {
    fn deserialize<D>(d: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let v = String::deserialize(d)?;
        Ok(match v.as_str() {
            "default" => Self::Default,
            "laser" => Self::Laser,
            _ if v.starts_with("rgba(") => Self::Rgba(v),
            _ => Self::Color(
                serde_json::from_value(serde_json::Value::String(v))
                    .map_err(serde::de::Error::custom)?,
            ),
        })
    }
}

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
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectOption {
    pub text: Text,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_url: Option<MultiUrl>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<HeaderIcon>,
}
impl SelectOption {
    pub fn new(text: Text, value: impl Into<String>) -> Self {
        Self {
            text,
            value: value.into(),
            multi_url: None,
            icon: None,
        }
    }
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_tips: Option<Text>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub behaviors: Vec<Behavior>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirm: Option<Confirm>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectType {
    Default,
    Text,
}
macro_rules! control_element {
    ($name:ident, $tag:ident, { $($field:ident : $type:ty),* $(,)? }) => {
        #[derive(Debug, Clone, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            tag: tags::$tag,
            #[serde(flatten)]
            pub control: Control,
            $(#[serde(skip_serializing_if = "Option::is_none")]
            pub $field: Option<$type>,)*
        }

        impl $name {
            pub fn new() -> Self {
                Self {
                    tag: tags::$tag::$tag,
                    control: Control::default(),
                    $($field: None,)*
                }
            }

            /// Identify this control for CardKit mutations.
            pub fn element_id(mut self, id: impl Into<String>) -> Self {
                self.control.element_id = Some(id.into());
                self
            }

            /// Choose a unique submission key for a form control.
            pub fn name(mut self, name: impl Into<String>) -> Self {
                self.control.name = Some(name.into());
                self
            }

            /// Require a value before submitting the form.
            pub fn required(mut self, required: bool) -> Self {
                self.control.required = Some(required);
                self
            }

            /// Show this plain text until the user chooses a value.
            pub fn placeholder(mut self, placeholder: Text) -> Self {
                self.control.placeholder = Some(placeholder);
                self
            }

            /// Set `default`, `fill`, or a width of at least 100 pixels.
            pub fn width(mut self, width: impl Into<String>) -> Self {
                self.control.width = Some(width.into());
                self
            }

            /// Append callback data for this control.
            pub fn behavior(mut self, behavior: Behavior) -> Self {
                self.control.behaviors.push(behavior);
                self
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }
    };
}
control_element!(Overflow, Overflow, { options: Vec<SelectOption> });
control_element!(StaticSelect, SelectStatic, { options: Vec<SelectOption>, initial_option: String, initial_index: u32, r#type: SelectType });
control_element!(MultiStaticSelect, MultiSelectStatic, { options: Vec<SelectOption>, selected_values: Vec<String>, r#type: SelectType });
control_element!(PersonSelect, SelectPerson, { options: Vec<PersonOption>, initial_option: String, r#type: SelectType });
control_element!(MultiPersonSelect, MultiSelectPerson, { options: Vec<PersonOption>, selected_values: Vec<String>, r#type: SelectType });
control_element!(DatePicker, DatePicker, { initial_date: String });
control_element!(TimePicker, PickerTime, { initial_time: String });
control_element!(DatetimePicker, PickerDatetime, { initial_datetime: String });

macro_rules! select_options {
    ($name:ident, $option:ty) => {
        impl $name {
            /// Append an option in display order.
            pub fn option(mut self, option: $option) -> Self {
                self.options.get_or_insert_with(Vec::new).push(option);
                self
            }
        }
    };
}

select_options!(Overflow, SelectOption);
select_options!(StaticSelect, SelectOption);
select_options!(MultiStaticSelect, SelectOption);
select_options!(PersonSelect, PersonOption);
select_options!(MultiPersonSelect, PersonOption);

impl StaticSelect {
    /// Select by option value. This takes precedence over `initial_index`.
    pub fn initial_option(mut self, value: impl Into<String>) -> Self {
        self.initial_option = Some(value.into());
        self
    }

    /// Use a one-based option index, or zero for no selection.
    pub fn initial_index(mut self, index: u32) -> Self {
        self.initial_index = Some(index);
        self
    }
}

impl MultiStaticSelect {
    /// Choose the initially selected option values.
    pub fn selected_values(mut self, values: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.selected_values = Some(values.into_iter().map(Into::into).collect());
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonOption {
    pub value: String,
}
impl PersonOption {
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageSelectOption {
    pub img_key: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled_tips: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hover_tips: Option<Text>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageSelectLayout {
    Stretch,
    Bisect,
    Trisect,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageSelectAspectRatio {
    #[serde(rename = "1:1")]
    OneToOne,
    #[serde(rename = "4:3")]
    FourToThree,
    #[serde(rename = "16:9")]
    SixteenToNine,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageSelect {
    tag: tags::SelectImg,
    #[serde(flatten)]
    pub control: Control,
    pub options: Vec<ImageSelectOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub multi_select: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub layout: Option<ImageSelectLayout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect_ratio: Option<ImageSelectAspectRatio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub can_preview: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<JsonValue>,
}
impl ImageSelect {
    pub fn new(options: Vec<ImageSelectOption>, behavior: Behavior) -> Self {
        Self {
            tag: tags::SelectImg::SelectImg,
            control: Control {
                behaviors: vec![behavior],
                ..Control::default()
            },
            options,
            multi_select: None,
            layout: None,
            aspect_ratio: None,
            can_preview: None,
            value: None,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checker {
    tag: tags::Checker,
    #[serde(flatten)]
    pub control: Control,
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
    pub padding: Option<String>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckedStyle {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub show_strikethrough: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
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
impl Checker {
    pub fn new() -> Self {
        Self {
            tag: tags::Checker::Checker,
            control: Control::default(),
            checked: None,
            text: None,
            overall_checkable: None,
            button_area: None,
            checked_style: None,
            padding: None,
        }
    }
}
impl Default for Checker {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ValidationError {
    /// The JSON shape cannot be decoded as this version of the card schema.
    #[error("invalid Card JSON 2.0 document")]
    InvalidDocument,
    /// Outbound 2.0 callback behaviors require an object payload.
    #[error("callback behavior requires an object")]
    InvalidCallbackValue,
    /// Only buttons and interactive containers support open_url in behaviors.
    #[error("open_url is not allowed for this control")]
    UnsupportedOpenUrl,
    #[error("Card JSON v2 requires schema 2.0")]
    InvalidSchema,
    #[error("Card JSON v2 supports shared cards only")]
    V2RequiresSharedCard,
    #[error("Card JSON v2 requires body.elements")]
    MissingBody,
    #[error("card_link requires url or all platform-specific URLs")]
    InvalidCardLink,
    #[error("streaming_config requires streaming_mode true")]
    StreamingConfigRequiresStreamingMode,
    #[error("header text tags require plain_text")]
    HeaderTagRequiresPlainText,
    #[error("header title supports at most four lines, got {0}")]
    InvalidHeaderTitleLines(u32),
    #[error("header subtitle supports at most one line, got {0}")]
    InvalidHeaderSubtitleLines(u32),
    #[error("invalid spacing {0:?}")]
    InvalidSpacing(String),
    #[error("invalid padding {0:?}")]
    InvalidPadding(String),
    #[error("invalid margin {0:?}")]
    InvalidMargin(String),
    #[error("column_set requires at least one column")]
    EmptyColumnSet,
    #[error("invalid column width {0:?}")]
    InvalidColumnWidth(String),
    #[error("column weight requires width weighted and a value from 1 through 5, got {0}")]
    InvalidColumnWeight(u8),
    #[error("column width and weight require column_set flex_mode none")]
    ColumnWidthRequiresFixedFlexMode,
    #[error("invalid div width {0:?}")]
    InvalidDivWidth(String),
    #[error("img size requires crop_center or crop_top scale_type")]
    ImageSizeRequiresCropScale,
    #[error("img_combination {mode:?} supports at most {} images, got {count}", image_combination_limit(*.mode))]
    TooManyImagesInCombination {
        mode: ImageCombinationMode,
        count: usize,
    },
    #[error("person_list lines must not be zero")]
    InvalidPersonListLines,
    #[error("chart_spec must be a JSON object")]
    InvalidChartSpec,
    #[error("invalid chart height {0:?}")]
    InvalidChartHeight(String),
    #[error("invalid element_id {0:?}")]
    InvalidElementId(String),
    #[error("duplicate element_id {0:?}")]
    DuplicateElementId(String),
    #[error("Card JSON v2 supports at most 200 elements, got {0}")]
    TooManyElements(usize),
    #[error("form {0:?} has no elements")]
    EmptyForm(String),
    #[error("invalid form name {0:?}")]
    InvalidFormName(String),
    #[error("duplicate form name {0:?}")]
    DuplicateFormName(String),
    #[error("form may only appear in body.elements")]
    FormNestedOutsideBody,
    #[error("table may only appear in body.elements")]
    TableNestedOutsideBody,
    #[error("select_img.multi_select requires a form")]
    MultiSelectImageOutsideForm,
    #[error("interactive_container requires at least one child element")]
    EmptyInteractiveContainer,
    #[error("interactive_container requires at least one behavior")]
    MissingInteractiveContainerBehavior,
    #[error("open_url requires a non-empty default_url, got {0:?}")]
    InvalidOpenUrl(String),
    #[error("invalid interactive_container width {0:?}")]
    InvalidInteractiveContainerWidth(String),
    #[error("invalid interactive_container height {0:?}")]
    InvalidInteractiveContainerHeight(String),
    #[error("invalid corner radius {0:?}")]
    InvalidCornerRadius(String),
    #[error("{0} requires at least one option")]
    EmptyOptions(&'static str),
    #[error("duplicate option value {0:?}")]
    DuplicateOptionValue(String),
    #[error("{0} requires initial value or placeholder")]
    MissingPickerValue(&'static str),
    #[error("{0} requires name inside a form")]
    MissingFormControlName(&'static str),
    #[error("form button must use form_action_type instead of behaviors")]
    ButtonBehaviorConflict,
    #[error("form_action_type is only valid for buttons inside a form")]
    FormActionOutsideForm,
    #[error("button outside a form requires a behavior")]
    MissingButtonBehavior,
    #[error("checker button_area supports at most three buttons, got {0}")]
    TooManyCheckerButtons(usize),
    #[error("header supports at most three text tags, got {0}")]
    TooManyHeaderTags(usize),
    #[error("Card JSON v2 supports at most five tables, got {0}")]
    TooManyTables(usize),
    #[error("table requires at least one column")]
    EmptyTableColumns,
    #[error("table requires at least one row")]
    EmptyTableRows,
    #[error("table supports at most 50 columns, got {0}")]
    TooManyTableColumns(usize),
    #[error("duplicate table column {0:?}")]
    DuplicateTableColumn(String),
    #[error("table page_size must be 1 through 10, got {0}")]
    InvalidTablePageSize(u8),
    #[error("invalid table column width {0:?}")]
    InvalidTableColumnWidth(String),
    #[error("invalid table row_height {0:?}")]
    InvalidTableRowHeight(String),
    #[error("invalid table row_max_height {0:?}")]
    InvalidTableRowMaxHeight(String),
    #[error("table row_max_height requires row_height auto")]
    TableRowMaxHeightRequiresAutoRowHeight,
    #[error("table row {row} contains an undeclared column")]
    UnknownTableRowColumn {
        /// Zero-based index of the affected row.
        row: usize,
    },
    #[error("duplicate form control name {0:?}")]
    DuplicateFormControlName(String),
    #[error("containers support at most five levels, got {0}")]
    TooDeeplyNestedContainer(usize),
    #[error("form {0:?} requires a submit button")]
    MissingFormSubmit(String),
    #[error("button inside a form requires form_action_type")]
    MissingFormButtonAction,
    #[error("button text requires plain_text")]
    ButtonTextRequiresPlainText,
    #[error("button text supports at most 100 characters, got {0}")]
    ButtonTextTooLong(usize),
    #[error("{0} requires plain_text")]
    PlainTextRequired(&'static str),
    #[error("{field} exceeds its maximum length with {length} characters")]
    TextTooLong { field: &'static str, length: usize },
    #[error("invalid control width {0:?}")]
    InvalidControlWidth(String),
    #[error("input max_length must be 1 through 1000, got {0}")]
    InvalidInputMaxLength(u32),
    #[error("{0} initial option {1:?} is not in options")]
    InvalidInitialOption(&'static str, String),
    #[error("select_static initial_index {0} is outside options")]
    InvalidInitialIndex(u32),
    #[error("invalid {0} initial value {1:?}")]
    InvalidPickerInitialValue(&'static str, String),
    #[error("select_img requires at least one behavior")]
    MissingImageSelectBehavior,
    #[error("select_img.can_preview is only supported inside a form")]
    ImagePreviewOutsideForm,
}

impl ValidationError {
    fn at(self, path: impl Into<String>) -> Box<CardValidationError> {
        let mut diagnostic = self.diagnostic();
        diagnostic.path = path.into();
        Box::new(CardValidationError {
            error: self,
            diagnostic,
        })
    }

    /// Stable machine-readable identifier for this validation rule.
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidDocument => "invalid_document",
            Self::InvalidCallbackValue => "invalid_callback_value",
            Self::UnsupportedOpenUrl => "unsupported_open_url",
            Self::InvalidSchema => "invalid_schema",
            Self::V2RequiresSharedCard => "v2_requires_shared_card",
            Self::MissingBody => "missing_body",
            Self::InvalidCardLink => "invalid_card_link",
            Self::StreamingConfigRequiresStreamingMode => {
                "streaming_config_requires_streaming_mode"
            }
            Self::HeaderTagRequiresPlainText => "header_tag_requires_plain_text",
            Self::InvalidHeaderTitleLines(_) => "invalid_header_title_lines",
            Self::InvalidHeaderSubtitleLines(_) => "invalid_header_subtitle_lines",
            Self::InvalidSpacing(_) => "invalid_spacing",
            Self::InvalidPadding(_) => "invalid_padding",
            Self::InvalidMargin(_) => "invalid_margin",
            Self::EmptyColumnSet => "empty_column_set",
            Self::InvalidColumnWidth(_) => "invalid_column_width",
            Self::InvalidColumnWeight(_) => "invalid_column_weight",
            Self::ColumnWidthRequiresFixedFlexMode => "column_layout_requires_fixed_flex_mode",
            Self::InvalidDivWidth(_) => "invalid_div_width",
            Self::ImageSizeRequiresCropScale => "image_size_requires_crop_scale",
            Self::TooManyImagesInCombination { .. } => "too_many_images_in_combination",
            Self::InvalidPersonListLines => "invalid_person_list_lines",
            Self::InvalidChartSpec => "invalid_chart_spec",
            Self::InvalidChartHeight(_) => "invalid_chart_height",
            Self::InvalidElementId(_) => "invalid_element_id",
            Self::DuplicateElementId(_) => "duplicate_element_id",
            Self::TooManyElements(_) => "too_many_elements",
            Self::EmptyForm(_) => "empty_form",
            Self::InvalidFormName(_) => "invalid_form_name",
            Self::DuplicateFormName(_) => "duplicate_form_name",
            Self::FormNestedOutsideBody => "form_nested_outside_body",
            Self::TableNestedOutsideBody => "table_nested_outside_body",
            Self::MultiSelectImageOutsideForm => "multi_select_image_outside_form",
            Self::EmptyInteractiveContainer => "empty_interactive_container",
            Self::MissingInteractiveContainerBehavior => "missing_interactive_container_behavior",
            Self::InvalidOpenUrl(_) => "invalid_open_url",
            Self::InvalidInteractiveContainerWidth(_) => "invalid_interactive_container_width",
            Self::InvalidInteractiveContainerHeight(_) => "invalid_interactive_container_height",
            Self::InvalidCornerRadius(_) => "invalid_corner_radius",
            Self::EmptyOptions(_) => "empty_options",
            Self::DuplicateOptionValue(_) => "duplicate_option_value",
            Self::MissingPickerValue(_) => "missing_picker_value",
            Self::MissingFormControlName(_) => "missing_form_control_name",
            Self::ButtonBehaviorConflict => "button_behavior_conflict",
            Self::FormActionOutsideForm => "form_action_outside_form",
            Self::MissingButtonBehavior => "missing_button_behavior",
            Self::TooManyCheckerButtons(_) => "too_many_checker_buttons",
            Self::TooManyHeaderTags(_) => "too_many_header_tags",
            Self::TooManyTables(_) => "too_many_tables",
            Self::EmptyTableColumns => "empty_table_columns",
            Self::EmptyTableRows => "empty_table_rows",
            Self::TooManyTableColumns(_) => "too_many_table_columns",
            Self::DuplicateTableColumn(_) => "duplicate_table_column",
            Self::InvalidTablePageSize(_) => "invalid_table_page_size",
            Self::InvalidTableColumnWidth(_) => "invalid_table_column_width",
            Self::InvalidTableRowHeight(_) => "invalid_table_row_height",
            Self::InvalidTableRowMaxHeight(_) => "invalid_table_row_max_height",
            Self::TableRowMaxHeightRequiresAutoRowHeight => {
                "table_row_max_height_requires_auto_row_height"
            }
            Self::UnknownTableRowColumn { .. } => "unknown_table_row_column",
            Self::DuplicateFormControlName(_) => "duplicate_form_control_name",
            Self::TooDeeplyNestedContainer(_) => "too_deeply_nested_container",
            Self::MissingFormSubmit(_) => "missing_form_submit",
            Self::MissingFormButtonAction => "missing_form_button_action",
            Self::ButtonTextRequiresPlainText => "button_text_requires_plain_text",
            Self::ButtonTextTooLong(_) => "button_text_too_long",
            Self::PlainTextRequired(_) => "plain_text_required",
            Self::TextTooLong { .. } => "text_too_long",
            Self::InvalidControlWidth(_) => "invalid_control_width",
            Self::InvalidInputMaxLength(_) => "invalid_input_max_length",
            Self::InvalidInitialOption(_, _) => "invalid_initial_option",
            Self::InvalidInitialIndex(_) => "invalid_initial_index",
            Self::InvalidPickerInitialValue(_, _) => "invalid_picker_initial_value",
            Self::MissingImageSelectBehavior => "missing_image_select_behavior",
            Self::ImagePreviewOutsideForm => "image_preview_outside_form",
        }
    }

    /// A stable, machine-readable description of this rule.
    ///
    /// This method is available even when the error originated from a local
    /// component validator.  For a concrete JSON Pointer in a Card document,
    /// use [`Card::validate_with_diagnostic`].
    pub fn diagnostic(&self) -> ValidationDiagnostic {
        match self {
            Self::InvalidMargin(_) => ValidationDiagnostic::new(
                self.code(),
                "/body/elements/*/margin",
                Some("margin_pixels_must_be_between_negative_99_and_99".to_string()),
                Some(vec!["-99px through 99px".to_string()]),
            ),
            Self::InvalidPadding(_) => ValidationDiagnostic::new(
                self.code(),
                "/body/padding",
                Some("padding_pixels_must_be_between_0_and_99".to_string()),
                Some(vec!["0px through 99px".to_string()]),
            ),
            Self::InvalidSpacing(_) => ValidationDiagnostic::new(
                self.code(),
                "/body/horizontal_spacing",
                Some("spacing_pixels_must_be_between_0_and_99".to_string()),
                Some(
                    vec![
                        "small",
                        "medium",
                        "large",
                        "extra_large",
                        "0px through 99px",
                    ]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                ),
            ),
            Self::InvalidColumnWidth(_) => ValidationDiagnostic::new(
                self.code(),
                "/body/elements/*/columns/*/width",
                Some("column_width_must_be_auto_weighted_or_16_to_600px".to_string()),
                Some(
                    vec!["auto", "weighted", "16px through 600px"]
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                ),
            ),
            Self::InvalidColumnWeight(_) => ValidationDiagnostic::new(
                self.code(),
                "/body/elements/*/columns/*/weight",
                Some("weight_requires_weighted_width_and_value_1_through_5".to_string()),
                Some((1..=5).map(|value| value.to_string()).collect()),
            ),
            Self::ColumnWidthRequiresFixedFlexMode => ValidationDiagnostic::new(
                self.code(),
                "/body/elements/*/flex_mode",
                Some("width_or_weight_requires_flex_mode_none".to_string()),
                Some(vec!["none".to_string()]),
            ),
            _ => ValidationDiagnostic::new(self.code(), "/", Some(self.code().to_string()), None),
        }
    }
}

// Borrow the names and IDs from the draft. Only an error allocates a path,
// recording the current node as we unwind, even for repeated siblings.
#[derive(Default)]
struct ValidationState<'a> {
    ids: BTreeSet<&'a str>,
    forms: BTreeSet<&'a str>,
    controls: BTreeSet<&'a str>,
    elements: usize,
    tables: usize,
    submitted: usize,
}

impl<'a> ValidationState<'a> {
    fn check_header(&mut self, header: &'a Header) -> Result<(), Box<CardValidationError>> {
        validate_padding(header.padding.as_deref()).map_err(|error| error.at("/header/padding"))?;
        self.check_tags(&header.text_tag_list)
            .map_err(|error| error.prefixed("/header/text_tag_list"))?;
        if let Some(lines) = header.title.lines
            && lines > 4
        {
            return Err(ValidationError::InvalidHeaderTitleLines(lines).at("/header/title/lines"));
        }
        if let Some(subtitle) = &header.subtitle
            && let Some(lines) = subtitle.lines
            && lines > 1
        {
            return Err(
                ValidationError::InvalidHeaderSubtitleLines(lines).at("/header/subtitle/lines")
            );
        }
        if let Some(localized) = &header.i18n_text_tag_list {
            for (locale, tags) in localized {
                self.check_tags(tags).map_err(|error| {
                    let locale = super::diagnostic::locale_name(locale);
                    error.prefixed(&format!("/header/i18n_text_tag_list/{locale}"))
                })?;
            }
        }
        Ok(())
    }

    fn check_tags(&mut self, tags: &'a [HeaderTag]) -> Result<(), Box<CardValidationError>> {
        if tags.len() > 3 {
            return Err(ValidationError::TooManyHeaderTags(tags.len()).at(""));
        }
        for (index, tag) in tags.iter().enumerate() {
            if tag.text.tag != TextTag::PlainText {
                return Err(
                    ValidationError::HeaderTagRequiresPlainText.at(format!("/{index}/text/tag"))
                );
            }
            self.check_id(tag.element_id.as_deref())
                .map_err(|error| error.at(format!("/{index}/element_id")))?;
        }
        Ok(())
    }

    fn check_id(&mut self, id: Option<&'a str>) -> Result<(), ValidationError> {
        if let Some(id) = id {
            if id.is_empty()
                || id.len() > 20
                || !id.starts_with(char::is_alphabetic)
                || !id.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            {
                return Err(ValidationError::InvalidElementId(id.to_owned()));
            }
            if !self.ids.insert(id) {
                return Err(ValidationError::DuplicateElementId(id.to_owned()));
            }
        }
        Ok(())
    }

    fn check_elements(
        &mut self,
        elements: &'a [Element],
        depth: usize,
        in_form: bool,
    ) -> Result<(), Box<CardValidationError>> {
        for (index, element) in elements.iter().enumerate() {
            self.elements += 1;
            self.check_element(element, depth, in_form)
                .map_err(|error| error.prefixed(&format!("/elements/{index}")))?;
        }
        Ok(())
    }

    fn check_element(
        &mut self,
        element: &'a Element,
        depth: usize,
        in_form: bool,
    ) -> Result<(), Box<CardValidationError>> {
        if let Some((tag, name, behaviors)) = element.control_fields() {
            if in_form {
                let name = name
                    .filter(|name| !name.trim().is_empty())
                    .ok_or_else(|| ValidationError::MissingFormControlName(tag).at("/name"))?;
                if !self.controls.insert(name) {
                    return Err(
                        ValidationError::DuplicateFormControlName(name.to_owned()).at("/name")
                    );
                }
            }
            check_behaviors(behaviors, matches!(element, Element::Button(_)))?;
        }
        if let Element::InteractiveContainer(container) = element {
            check_behaviors(&container.behaviors, true)?;
        }
        element
            .validate_local(depth == 0, in_form)
            .map_err(|error| {
                if let ValidationError::UnknownTableRowColumn { row } = error {
                    return error.at(format!("/rows/{row}"));
                }
                let field = element_error_field(element, &error);
                error.at(format!("/{field}"))
            })?;
        self.check_id(element.id())
            .map_err(|error| error.at("/element_id"))?;

        match element {
            Element::Button(button) if button.form_action_type == Some(FormActionType::Submit) => {
                self.submitted += 1;
            }
            Element::Table(_) => self.tables += 1,
            Element::ColumnSet(set) => {
                let depth = next_container_depth(depth).map_err(|error| error.at("/columns"))?;
                for (index, column) in set.columns.iter().enumerate() {
                    validate_column(column).map_err(|error| {
                        let field = match error {
                            ValidationError::InvalidColumnWidth(_) => "width",
                            ValidationError::InvalidColumnWeight(_) => "weight",
                            _ => layout_field(&error, column.horizontal_spacing.as_ref()),
                        };
                        error.at(format!("/columns/{index}/{field}"))
                    })?;
                    if set
                        .flex_mode
                        .is_some_and(|mode| mode != ColumnFlexMode::None)
                        && (column.width.is_some() || column.weight.is_some())
                    {
                        return Err(
                            ValidationError::ColumnWidthRequiresFixedFlexMode.at("/flex_mode")
                        );
                    }
                    self.check_elements(&column.elements, depth, in_form)
                        .map_err(|error| error.prefixed(&format!("/columns/{index}")))?;
                }
            }
            Element::Form(form) => {
                if !self.forms.insert(&form.name) {
                    return Err(ValidationError::DuplicateFormName(form.name.clone()).at("/name"));
                }
                let before = self.submitted;
                self.check_elements(&form.elements, depth + 1, true)?;
                if self.submitted == before {
                    return Err(
                        ValidationError::MissingFormSubmit(form.name.clone()).at("/elements")
                    );
                }
            }
            Element::CollapsiblePanel(panel) => {
                let depth = next_container_depth(depth).map_err(|error| error.at("/elements"))?;
                self.check_elements(&panel.elements, depth, in_form)?;
            }
            Element::InteractiveContainer(container) => {
                let depth = next_container_depth(depth).map_err(|error| error.at("/elements"))?;
                self.check_elements(&container.elements, depth, in_form)?;
            }
            Element::Checker(checker) => {
                if let Some(area) = &checker.button_area {
                    for (index, button) in area.buttons.iter().enumerate() {
                        self.elements += 1;
                        check_behaviors(&button.behaviors, true).map_err(|error| {
                            error.prefixed(&format!("/button_area/buttons/{index}"))
                        })?;
                        validate_button(button, in_form).map_err(|error| {
                            let field = button_error_field(&error);
                            error.at(format!("/button_area/buttons/{index}/{field}"))
                        })?;
                        self.check_id(button.element_id.as_deref())
                            .map_err(|error| {
                                error.at(format!("/button_area/buttons/{index}/element_id"))
                            })?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn check_behaviors(
    behaviors: &[Behavior],
    allow_open_url: bool,
) -> Result<(), Box<CardValidationError>> {
    for (index, behavior) in behaviors.iter().enumerate() {
        match behavior {
            Behavior::Callback { value } if !value.is_object() => {
                return Err(
                    ValidationError::InvalidCallbackValue.at(format!("/behaviors/{index}/value"))
                );
            }
            Behavior::OpenUrl { .. } if !allow_open_url => {
                return Err(
                    ValidationError::UnsupportedOpenUrl.at(format!("/behaviors/{index}/type"))
                );
            }
            Behavior::OpenUrl { default_url, .. } if default_url.trim().is_empty() => {
                return Err(ValidationError::InvalidOpenUrl(default_url.clone())
                    .at(format!("/behaviors/{index}/default_url")));
            }
            _ => {}
        }
    }
    Ok(())
}

fn layout_field(error: &ValidationError, horizontal: Option<&Spacing>) -> &'static str {
    match error {
        ValidationError::InvalidPadding(_) => "padding",
        ValidationError::InvalidMargin(_) => "margin",
        ValidationError::InvalidSpacing(value) if matches!(horizontal, Some(Spacing::Pixels(spacing)) if spacing == value) => {
            "horizontal_spacing"
        }
        _ => "vertical_spacing",
    }
}

fn text_field(field: &'static str) -> &'static str {
    match field {
        "confirm.title" => "confirm/title",
        "confirm.text" => "confirm/text",
        "select_option.text"
        | "select_img.option.disabled_tips"
        | "select_img.option.hover_tips" => "options",
        _ => field.rsplit('.').next().unwrap_or(field),
    }
}

fn button_error_field(error: &ValidationError) -> &'static str {
    match error {
        ValidationError::ButtonTextRequiresPlainText | ValidationError::ButtonTextTooLong(_) => {
            "text"
        }
        ValidationError::MissingButtonBehavior | ValidationError::ButtonBehaviorConflict => {
            "behaviors"
        }
        ValidationError::MissingFormButtonAction | ValidationError::FormActionOutsideForm => {
            "form_action_type"
        }
        ValidationError::InvalidControlWidth(_) => "width",
        ValidationError::InvalidMargin(_) => "margin",
        ValidationError::PlainTextRequired(field) | ValidationError::TextTooLong { field, .. } => {
            text_field(field)
        }
        _ => "tag",
    }
}

fn element_error_field(element: &Element, error: &ValidationError) -> &'static str {
    if matches!(element, Element::Button(_)) {
        return button_error_field(error);
    }
    match error {
        ValidationError::InvalidPadding(_)
        | ValidationError::InvalidMargin(_)
        | ValidationError::InvalidSpacing(_) => {
            let horizontal = match element {
                Element::ColumnSet(set) => set.horizontal_spacing.as_ref(),
                Element::CollapsiblePanel(panel) => panel.horizontal_spacing.as_ref(),
                Element::Form(form) => form.horizontal_spacing.as_ref(),
                _ => None,
            };
            layout_field(error, horizontal)
        }
        ValidationError::InvalidDivWidth(_)
        | ValidationError::InvalidControlWidth(_)
        | ValidationError::InvalidInteractiveContainerWidth(_) => "width",
        ValidationError::ImageSizeRequiresCropScale => "scale_type",
        ValidationError::InvalidCornerRadius(_)
            if matches!(element, Element::CollapsiblePanel(_)) =>
        {
            "border/corner_radius"
        }
        ValidationError::InvalidCornerRadius(_) => "corner_radius",
        ValidationError::TooManyImagesInCombination { .. } => "img_list",
        ValidationError::InvalidPersonListLines => "lines",
        ValidationError::InvalidChartSpec => "chart_spec",
        ValidationError::InvalidChartHeight(_)
        | ValidationError::InvalidInteractiveContainerHeight(_) => "height",
        ValidationError::EmptyTableColumns
        | ValidationError::TooManyTableColumns(_)
        | ValidationError::DuplicateTableColumn(_)
        | ValidationError::InvalidTableColumnWidth(_)
        | ValidationError::EmptyColumnSet => "columns",
        ValidationError::EmptyTableRows => "rows",
        ValidationError::InvalidTablePageSize(_) => "page_size",
        ValidationError::InvalidTableRowHeight(_) => "row_height",
        ValidationError::InvalidTableRowMaxHeight(_)
        | ValidationError::TableRowMaxHeightRequiresAutoRowHeight => "row_max_height",
        ValidationError::InvalidFormName(_) => "name",
        ValidationError::EmptyForm(_) | ValidationError::EmptyInteractiveContainer => "elements",
        ValidationError::MissingInteractiveContainerBehavior
        | ValidationError::MissingImageSelectBehavior => "behaviors",
        ValidationError::InvalidInputMaxLength(_) => "max_length",
        ValidationError::ImagePreviewOutsideForm => "can_preview",
        ValidationError::MultiSelectImageOutsideForm => "multi_select",
        ValidationError::TooManyCheckerButtons(_) => "button_area/buttons",
        ValidationError::EmptyOptions(_) | ValidationError::DuplicateOptionValue(_) => "options",
        ValidationError::MissingPickerValue(_) => "placeholder",
        ValidationError::InvalidInitialOption("multi_select_static" | "multi_select_person", _) => {
            "selected_values"
        }
        ValidationError::InvalidInitialOption(_, _) => "initial_option",
        ValidationError::InvalidInitialIndex(_) => "initial_index",
        ValidationError::InvalidPickerInitialValue("date_picker", _) => "initial_date",
        ValidationError::InvalidPickerInitialValue("picker_time", _) => "initial_time",
        ValidationError::InvalidPickerInitialValue(_, _) => "initial_datetime",
        ValidationError::PlainTextRequired(field) | ValidationError::TextTooLong { field, .. } => {
            text_field(field)
        }
        _ => "tag",
    }
}

fn validate_control(control: &Control) -> Result<(), ValidationError> {
    validate_optional_plain_text(control.placeholder.as_ref(), "control.placeholder", None)?;
    validate_optional_plain_text(
        control.disabled_tips.as_ref(),
        "control.disabled_tips",
        None,
    )?;
    validate_optional_plain_text(control.hover_tips.as_ref(), "control.hover_tips", None)?;
    validate_optional_confirm(control.confirm.as_ref())?;
    validate_margin(control.margin.as_deref())?;
    validate_control_width(control.width.as_deref())?;
    Ok(())
}

fn validate_plain_text(
    text: &Text,
    field: &'static str,
    maximum_length: Option<usize>,
) -> Result<(), ValidationError> {
    if text.tag != TextTag::PlainText {
        return Err(ValidationError::PlainTextRequired(field));
    }
    if let Some(maximum_length) = maximum_length {
        let length = text.content.chars().count();
        if length > maximum_length {
            return Err(ValidationError::TextTooLong { field, length });
        }
    }
    Ok(())
}

fn validate_optional_plain_text(
    text: Option<&Text>,
    field: &'static str,
    maximum_length: Option<usize>,
) -> Result<(), ValidationError> {
    text.map_or(Ok(()), |text| {
        validate_plain_text(text, field, maximum_length)
    })
}

fn validate_optional_confirm(confirm: Option<&Confirm>) -> Result<(), ValidationError> {
    if let Some(confirm) = confirm {
        validate_plain_text(&confirm.title, "confirm.title", None)?;
        validate_plain_text(&confirm.text, "confirm.text", None)?;
    }
    Ok(())
}

fn valid_pixels(value: &str, min: i16, max: i16) -> bool {
    value
        .strip_suffix("px")
        .and_then(|value| value.parse::<i16>().ok())
        .is_some_and(|value| (min..=max).contains(&value))
}

fn valid_min_pixels(value: &str, min: u32) -> bool {
    value
        .strip_suffix("px")
        .and_then(|value| value.parse::<u32>().ok())
        .is_some_and(|value| value >= min)
}

fn validate_control_width(value: Option<&str>) -> Result<(), ValidationError> {
    if let Some(value) = value
        && value != "default"
        && value != "fill"
        && !valid_min_pixels(value, 100)
    {
        return Err(ValidationError::InvalidControlWidth(value.to_string()));
    }
    Ok(())
}

fn valid_box_pixels(value: &str, min: i16, max: i16) -> bool {
    let values: Vec<_> = value.split_ascii_whitespace().collect();
    (1..=4).contains(&values.len())
        && values
            .into_iter()
            .all(|value| valid_pixels(value, min, max))
}

fn valid_corner_radius(value: &str) -> bool {
    value
        .strip_suffix("px")
        .and_then(|value| value.parse::<u32>().ok())
        .is_some()
        || value
            .strip_suffix('%')
            .and_then(|value| value.parse::<u8>().ok())
            .is_some_and(|value| value <= 100)
}

fn validate_spacing(spacing: &Spacing) -> Result<(), ValidationError> {
    match spacing {
        Spacing::Pixels(value) if !valid_pixels(value, 0, 99) => {
            Err(ValidationError::InvalidSpacing(value.clone()))
        }
        _ => Ok(()),
    }
}

fn validate_padding(value: Option<&str>) -> Result<(), ValidationError> {
    if let Some(value) = value
        && !valid_box_pixels(value, 0, 99)
    {
        return Err(ValidationError::InvalidPadding(value.to_string()));
    }
    Ok(())
}

fn validate_margin(value: Option<&str>) -> Result<(), ValidationError> {
    if let Some(value) = value
        && !valid_box_pixels(value, -99, 99)
    {
        return Err(ValidationError::InvalidMargin(value.to_string()));
    }
    Ok(())
}

fn validate_layout(
    padding: Option<&str>,
    margin: Option<&str>,
    horizontal_spacing: Option<&Spacing>,
    vertical_spacing: Option<&Spacing>,
) -> Result<(), ValidationError> {
    validate_padding(padding)?;
    validate_margin(margin)?;
    if let Some(spacing) = horizontal_spacing {
        validate_spacing(spacing)?;
    }
    if let Some(spacing) = vertical_spacing {
        validate_spacing(spacing)?;
    }
    Ok(())
}

fn validate_body(body: &Body) -> Result<(), ValidationError> {
    validate_layout(
        body.padding.as_deref(),
        None,
        body.horizontal_spacing.as_ref(),
        body.vertical_spacing.as_ref(),
    )
}

fn validate_column(column: &Column) -> Result<(), ValidationError> {
    validate_layout(
        column.padding.as_deref(),
        column.margin.as_deref(),
        column.horizontal_spacing.as_ref(),
        column.vertical_spacing.as_ref(),
    )?;
    match &column.width {
        Some(ColumnWidth::Pixels(value)) if !valid_pixels(value, 16, 600) => {
            Err(ValidationError::InvalidColumnWidth(value.clone()))
        }
        _ if column
            .weight
            .is_some_and(|weight| !(1..=5).contains(&weight)) =>
        {
            Err(ValidationError::InvalidColumnWeight(
                column.weight.unwrap_or_default(),
            ))
        }
        _ if column.weight.is_some() && !matches!(column.width, Some(ColumnWidth::Weighted)) => {
            Err(ValidationError::InvalidColumnWeight(
                column.weight.unwrap_or_default(),
            ))
        }
        _ => Ok(()),
    }
}

fn validate_column_set(column_set: &ColumnSet) -> Result<(), ValidationError> {
    if column_set.columns.is_empty() {
        return Err(ValidationError::EmptyColumnSet);
    }
    validate_margin(column_set.margin.as_deref())?;
    if let Some(spacing) = &column_set.horizontal_spacing {
        validate_spacing(spacing)?;
    }
    Ok(())
}

fn image_combination_limit(mode: ImageCombinationMode) -> usize {
    match mode {
        ImageCombinationMode::Double => 2,
        ImageCombinationMode::Triple => 3,
        ImageCombinationMode::Bisect => 6,
        ImageCombinationMode::Trisect => 9,
    }
}

fn validate_image_combination(element: &ImageCombination) -> Result<(), ValidationError> {
    validate_margin(element.margin.as_deref())?;
    if let Some(corner_radius) = &element.corner_radius
        && !valid_corner_radius(corner_radius)
    {
        return Err(ValidationError::InvalidCornerRadius(corner_radius.clone()));
    }
    let limit = image_combination_limit(element.combination_mode);
    if element.img_list.len() > limit {
        return Err(ValidationError::TooManyImagesInCombination {
            mode: element.combination_mode,
            count: element.img_list.len(),
        });
    }
    Ok(())
}

fn validate_chart(chart: &Chart) -> Result<(), ValidationError> {
    validate_margin(chart.margin.as_deref())?;
    if !matches!(chart.chart_spec.as_value(), serde_json::Value::Object(_)) {
        return Err(ValidationError::InvalidChartSpec);
    }
    if let Some(height) = &chart.height
        && height != "auto"
        && !valid_pixels(height, 1, 999)
    {
        return Err(ValidationError::InvalidChartHeight(height.clone()));
    }
    Ok(())
}

fn validate_div(div: &Div) -> Result<(), ValidationError> {
    validate_margin(div.margin.as_deref())?;
    if let Some(width) = &div.width
        && width != "fill"
        && width != "auto"
        && !valid_pixels(width, 16, 999)
    {
        return Err(ValidationError::InvalidDivWidth(width.clone()));
    }
    Ok(())
}

fn validate_image(image: &Image) -> Result<(), ValidationError> {
    validate_margin(image.margin.as_deref())?;
    validate_plain_text(&image.alt, "img.alt", None)?;
    validate_optional_plain_text(image.title.as_ref(), "img.title", None)?;
    if let Some(corner_radius) = &image.corner_radius
        && !valid_corner_radius(corner_radius)
    {
        return Err(ValidationError::InvalidCornerRadius(corner_radius.clone()));
    }
    if image.size.is_some() && matches!(image.scale_type, Some(ImageScale::FitHorizontal)) {
        return Err(ValidationError::ImageSizeRequiresCropScale);
    }
    Ok(())
}

fn validate_person(person: &Person) -> Result<(), ValidationError> {
    validate_margin(person.margin.as_deref())
}

fn validate_person_list(person_list: &PersonList) -> Result<(), ValidationError> {
    validate_margin(person_list.margin.as_deref())?;
    if person_list.lines == Some(0) {
        return Err(ValidationError::InvalidPersonListLines);
    }
    Ok(())
}

fn validate_collapsible_panel(panel: &CollapsiblePanel) -> Result<(), ValidationError> {
    validate_layout(
        panel.padding.as_deref(),
        panel.margin.as_deref(),
        panel.horizontal_spacing.as_ref(),
        panel.vertical_spacing.as_ref(),
    )?;
    if let Some(border) = &panel.border
        && let Some(corner_radius) = &border.corner_radius
        && !valid_corner_radius(corner_radius)
    {
        return Err(ValidationError::InvalidCornerRadius(corner_radius.clone()));
    }
    Ok(())
}

fn validate_interactive_container(container: &InteractiveContainer) -> Result<(), ValidationError> {
    if container.behaviors.is_empty() {
        return Err(ValidationError::MissingInteractiveContainerBehavior);
    }
    validate_optional_plain_text(
        container.disabled_tips.as_ref(),
        "interactive_container.disabled_tips",
        None,
    )?;
    validate_optional_plain_text(
        container.hover_tips.as_ref(),
        "interactive_container.hover_tips",
        None,
    )?;
    validate_optional_confirm(container.confirm.as_ref())?;
    validate_layout(
        container.padding.as_deref(),
        container.margin.as_deref(),
        None,
        None,
    )?;
    if let Some(width) = &container.width
        && width != "fill"
        && width != "auto"
        && !valid_pixels(width, 16, 999)
    {
        return Err(ValidationError::InvalidInteractiveContainerWidth(
            width.clone(),
        ));
    }
    if let Some(height) = &container.height
        && height != "auto"
        && !valid_pixels(height, 10, 999)
    {
        return Err(ValidationError::InvalidInteractiveContainerHeight(
            height.clone(),
        ));
    }
    if let Some(corner_radius) = &container.corner_radius
        && !valid_corner_radius(corner_radius)
    {
        return Err(ValidationError::InvalidCornerRadius(corner_radius.clone()));
    }
    Ok(())
}

fn validate_form(form: &Form) -> Result<(), ValidationError> {
    if form.name.trim().is_empty() {
        return Err(ValidationError::InvalidFormName(form.name.clone()));
    }
    if let Some(padding) = form.padding.as_deref()
        && !valid_box_pixels(padding, -99, 99)
    {
        return Err(ValidationError::InvalidPadding(padding.to_string()));
    }
    validate_margin(form.margin.as_deref())?;
    if let Some(spacing) = &form.horizontal_spacing {
        validate_spacing(spacing)?;
    }
    if let Some(spacing) = &form.vertical_spacing {
        validate_spacing(spacing)?;
    }
    Ok(())
}

fn validate_button(button: &Button, in_form: bool) -> Result<(), ValidationError> {
    if button.form_action_type.is_some() {
        if !in_form {
            return Err(ValidationError::FormActionOutsideForm);
        }
        if !button.behaviors.is_empty() {
            return Err(ValidationError::ButtonBehaviorConflict);
        }
    }
    if let Some(text) = &button.text {
        if text.tag != TextTag::PlainText {
            return Err(ValidationError::ButtonTextRequiresPlainText);
        }
        let length = text.content.chars().count();
        if length > 100 {
            return Err(ValidationError::ButtonTextTooLong(length));
        }
    }
    validate_optional_plain_text(button.disabled_tips.as_ref(), "button.disabled_tips", None)?;
    validate_optional_plain_text(button.hover_tips.as_ref(), "button.hover_tips", None)?;
    validate_optional_confirm(button.confirm.as_ref())?;
    validate_margin(button.margin.as_deref())?;
    validate_control_width(button.width.as_deref())
}

fn validate_input(input: &Input) -> Result<(), ValidationError> {
    validate_optional_plain_text(input.placeholder.as_ref(), "input.placeholder", Some(100))?;
    validate_optional_plain_text(input.label.as_ref(), "input.label", None)?;
    validate_optional_plain_text(input.disabled_tips.as_ref(), "input.disabled_tips", None)?;
    validate_optional_plain_text(input.hover_tips.as_ref(), "input.hover_tips", None)?;
    validate_optional_confirm(input.confirm.as_ref())?;
    validate_margin(input.margin.as_deref())?;
    validate_control_width(input.width.as_deref())?;
    if input
        .max_length
        .is_some_and(|length| !(1..=1000).contains(&length))
    {
        return Err(ValidationError::InvalidInputMaxLength(
            input.max_length.unwrap_or_default(),
        ));
    }
    Ok(())
}

fn validate_options(
    options: &[SelectOption],
    maximum_text_length: Option<usize>,
) -> Result<(), ValidationError> {
    let mut values = BTreeSet::new();
    for option in options {
        validate_plain_text(&option.text, "select_option.text", maximum_text_length)?;
        if !values.insert(&option.value) {
            return Err(ValidationError::DuplicateOptionValue(option.value.clone()));
        }
    }
    Ok(())
}

fn validate_person_options(options: &[PersonOption]) -> Result<(), ValidationError> {
    let mut values = BTreeSet::new();
    for option in options {
        if !values.insert(&option.value) {
            return Err(ValidationError::DuplicateOptionValue(option.value.clone()));
        }
    }
    Ok(())
}

fn validate_image_options(options: &[ImageSelectOption]) -> Result<(), ValidationError> {
    let mut values = BTreeSet::new();
    for option in options {
        validate_optional_plain_text(
            option.disabled_tips.as_ref(),
            "select_img.option.disabled_tips",
            None,
        )?;
        validate_optional_plain_text(
            option.hover_tips.as_ref(),
            "select_img.option.hover_tips",
            None,
        )?;
        if !values.insert(&option.value) {
            return Err(ValidationError::DuplicateOptionValue(option.value.clone()));
        }
    }
    Ok(())
}

fn validate_initial_option(
    tag: &'static str,
    initial: Option<&str>,
    options: Option<&[SelectOption]>,
) -> Result<(), ValidationError> {
    if let (Some(initial), Some(options)) = (initial, options)
        && !options.iter().any(|option| option.value == initial)
    {
        return Err(ValidationError::InvalidInitialOption(
            tag,
            initial.to_string(),
        ));
    }
    Ok(())
}

fn validate_selected_values(
    tag: &'static str,
    selected: Option<&[String]>,
    options: Option<&[SelectOption]>,
) -> Result<(), ValidationError> {
    if let (Some(selected), Some(options)) = (selected, options) {
        for value in selected {
            if !options.iter().any(|option| option.value == *value) {
                return Err(ValidationError::InvalidInitialOption(tag, value.clone()));
            }
        }
    }
    Ok(())
}

fn validate_person_initial_option(
    tag: &'static str,
    initial: Option<&str>,
    options: Option<&[PersonOption]>,
) -> Result<(), ValidationError> {
    if let (Some(initial), Some(options)) = (initial, options)
        && !options.iter().any(|option| option.value == initial)
    {
        return Err(ValidationError::InvalidInitialOption(
            tag,
            initial.to_string(),
        ));
    }
    Ok(())
}

fn validate_person_selected_values(
    tag: &'static str,
    selected: Option<&[String]>,
    options: Option<&[PersonOption]>,
) -> Result<(), ValidationError> {
    if let (Some(selected), Some(options)) = (selected, options) {
        for value in selected {
            if !options.iter().any(|option| option.value == *value) {
                return Err(ValidationError::InvalidInitialOption(tag, value.clone()));
            }
        }
    }
    Ok(())
}

fn valid_date(value: &str) -> bool {
    let mut pieces = value.split('-');
    let year = pieces.next();
    let month = pieces.next();
    let day = pieces.next();
    value.len() == 10
        && pieces.next().is_none()
        && year.is_some_and(|value| {
            value.len() == 4 && value.bytes().all(|byte| byte.is_ascii_digit())
        })
        && month
            .filter(|value| value.len() == 2 && value.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|value| value.parse::<u8>().ok())
            .is_some_and(|value| (1..=12).contains(&value))
        && day
            .filter(|value| value.len() == 2 && value.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|value| value.parse::<u8>().ok())
            .is_some_and(|value| (1..=31).contains(&value))
}

fn valid_time(value: &str) -> bool {
    let mut pieces = value.split(':');
    let hour = pieces.next();
    let minute = pieces.next();
    value.len() == 5
        && pieces.next().is_none()
        && hour
            .filter(|value| value.len() == 2 && value.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|value| value.parse::<u8>().ok())
            .is_some_and(|value| value <= 23)
        && minute
            .filter(|value| value.len() == 2 && value.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|value| value.parse::<u8>().ok())
            .is_some_and(|value| value <= 59)
}

fn validate_image_select(select: &ImageSelect) -> Result<(), ValidationError> {
    validate_control(&select.control)?;
    if select.control.behaviors.is_empty() {
        return Err(ValidationError::MissingImageSelectBehavior);
    }
    validate_image_options(&select.options)
}

fn validate_checker(checker: &Checker) -> Result<(), ValidationError> {
    validate_control(&checker.control)?;
    if let Some(padding) = checker.padding.as_deref()
        && !valid_box_pixels(padding, -99, 99)
    {
        return Err(ValidationError::InvalidPadding(padding.to_string()));
    }
    Ok(())
}

fn validate_table(table: &Table) -> Result<(), ValidationError> {
    if table.columns.is_empty() {
        return Err(ValidationError::EmptyTableColumns);
    }
    if table.rows.is_empty() {
        return Err(ValidationError::EmptyTableRows);
    }
    if table.columns.len() > 50 {
        return Err(ValidationError::TooManyTableColumns(table.columns.len()));
    }
    let mut columns = BTreeSet::new();
    for column in &table.columns {
        if !columns.insert(&column.name) {
            return Err(ValidationError::DuplicateTableColumn(column.name.clone()));
        }
        if let Some(width) = &column.width
            && width != "auto"
            && !width.ends_with('%')
            && !valid_pixels(width, 80, 600)
        {
            return Err(ValidationError::InvalidTableColumnWidth(width.clone()));
        }
    }
    if let Some(page_size) = table.page_size
        && !(1..=10).contains(&page_size)
    {
        return Err(ValidationError::InvalidTablePageSize(page_size));
    }
    for (index, row) in table.rows.iter().enumerate() {
        if row.keys().any(|column| !columns.contains(column)) {
            return Err(ValidationError::UnknownTableRowColumn { row: index });
        }
    }
    if let Some(TableRowHeight::Pixels(height)) = &table.row_height
        && !valid_pixels(height, 32, 124)
    {
        return Err(ValidationError::InvalidTableRowHeight(height.clone()));
    }
    if let Some(height) = &table.row_max_height
        && !valid_pixels(height, 32, 999)
    {
        return Err(ValidationError::InvalidTableRowMaxHeight(height.clone()));
    }
    if table.row_max_height.is_some() && table.row_height != Some(TableRowHeight::Auto) {
        return Err(ValidationError::TableRowMaxHeightRequiresAutoRowHeight);
    }
    validate_margin(table.margin.as_deref())?;
    Ok(())
}

fn next_container_depth(depth: usize) -> Result<usize, ValidationError> {
    let next = depth + 1;
    if next > 5 {
        return Err(ValidationError::TooDeeplyNestedContainer(next));
    }
    Ok(next)
}

impl Element {
    fn id(&self) -> Option<&str> {
        match self {
            Element::Div(value) => value.element_id.as_deref(),
            Element::Markdown(value) => value.element_id.as_deref(),
            Element::Img(value) => value.element_id.as_deref(),
            Element::ImgCombination(value) => value.element_id.as_deref(),
            Element::Person(value) => value.element_id.as_deref(),
            Element::PersonList(value) => value.element_id.as_deref(),
            Element::Chart(value) => value.element_id.as_deref(),
            Element::Hr(value) => value.element_id.as_deref(),
            Element::ColumnSet(value) => value.element_id.as_deref(),
            Element::CollapsiblePanel(value) => value.element_id.as_deref(),
            Element::Form(value) => value.element_id.as_deref(),
            Element::InteractiveContainer(value) => value.element_id.as_deref(),
            Element::Button(value) => value.element_id.as_deref(),
            Element::Input(value) => value.element_id.as_deref(),
            Element::Overflow(value) => value.control.element_id.as_deref(),
            Element::SelectStatic(value) => value.control.element_id.as_deref(),
            Element::MultiSelectStatic(value) => value.control.element_id.as_deref(),
            Element::SelectPerson(value) => value.control.element_id.as_deref(),
            Element::MultiSelectPerson(value) => value.control.element_id.as_deref(),
            Element::DatePicker(value) => value.control.element_id.as_deref(),
            Element::PickerTime(value) => value.control.element_id.as_deref(),
            Element::PickerDatetime(value) => value.control.element_id.as_deref(),
            Element::SelectImg(value) => value.control.element_id.as_deref(),
            Element::Checker(value) => value.control.element_id.as_deref(),
            Element::Table(_) => None,
        }
    }

    fn control_fields(&self) -> Option<(&'static str, Option<&str>, &[Behavior])> {
        let (tag, control) = match self {
            Self::Input(input) => return Some(("input", input.name.as_deref(), &input.behaviors)),
            Self::Button(button) => {
                return Some(("button", button.name.as_deref(), &button.behaviors));
            }
            Self::Overflow(value) => ("overflow", &value.control),
            Self::SelectStatic(value) => ("select_static", &value.control),
            Self::MultiSelectStatic(value) => ("multi_select_static", &value.control),
            Self::SelectPerson(value) => ("select_person", &value.control),
            Self::MultiSelectPerson(value) => ("multi_select_person", &value.control),
            Self::DatePicker(value) => ("date_picker", &value.control),
            Self::PickerTime(value) => ("picker_time", &value.control),
            Self::PickerDatetime(value) => ("picker_datetime", &value.control),
            Self::SelectImg(value) => ("select_img", &value.control),
            Self::Checker(value) => ("checker", &value.control),
            _ => return None,
        };
        Some((tag, control.name.as_deref(), &control.behaviors))
    }

    fn validate_local(&self, root: bool, in_form: bool) -> Result<(), ValidationError> {
        match self {
            Element::Div(element) => validate_div(element),
            Element::Markdown(element) => validate_margin(element.margin.as_deref()),
            Element::Img(element) => validate_image(element),
            Element::ImgCombination(element) => validate_image_combination(element),
            Element::Person(element) => validate_person(element),
            Element::PersonList(element) => validate_person_list(element),
            Element::Chart(element) => validate_chart(element),
            Element::Hr(element) => validate_margin(element.margin.as_deref()),
            Element::Button(element) => {
                validate_button(element, in_form)?;
                if in_form && element.form_action_type.is_none() {
                    return Err(ValidationError::MissingFormButtonAction);
                }
                if !in_form && element.behaviors.is_empty() {
                    return Err(ValidationError::MissingButtonBehavior);
                }
                Ok(())
            }
            Element::Input(element) => validate_input(element),
            Element::ColumnSet(element) => validate_column_set(element),
            Element::Form(element) => {
                if !root {
                    return Err(ValidationError::FormNestedOutsideBody);
                }
                if element.elements.is_empty() {
                    return Err(ValidationError::EmptyForm(element.name.clone()));
                }
                validate_form(element)
            }
            Element::CollapsiblePanel(element) => validate_collapsible_panel(element),
            Element::InteractiveContainer(element) => {
                if element.elements.is_empty() {
                    return Err(ValidationError::EmptyInteractiveContainer);
                }
                validate_interactive_container(element)
            }
            Element::Table(table) if root => validate_table(table),
            Element::Table(_) => Err(ValidationError::TableNestedOutsideBody),
            Element::Overflow(element) => {
                validate_control(&element.control)?;
                let options = element
                    .options
                    .as_deref()
                    .ok_or(ValidationError::EmptyOptions("overflow"))?;
                if options.is_empty() {
                    return Err(ValidationError::EmptyOptions("overflow"));
                }
                validate_options(options, Some(100))?;
                Ok(())
            }
            Element::SelectStatic(element) => {
                validate_control(&element.control)?;
                if let Some(options) = &element.options {
                    validate_options(options, None)?;
                }
                validate_initial_option(
                    "select_static",
                    element.initial_option.as_deref(),
                    element.options.as_deref(),
                )?;
                if element.initial_option.is_none()
                    && let (Some(index), Some(options)) =
                        (element.initial_index, element.options.as_deref())
                    && index > options.len() as u32
                {
                    return Err(ValidationError::InvalidInitialIndex(index));
                }
                Ok(())
            }
            Element::MultiSelectStatic(element) => {
                validate_control(&element.control)?;
                if let Some(options) = &element.options {
                    validate_options(options, None)?;
                }
                validate_selected_values(
                    "multi_select_static",
                    element.selected_values.as_deref(),
                    element.options.as_deref(),
                )?;
                Ok(())
            }
            Element::SelectPerson(element) => {
                validate_control(&element.control)?;
                if let Some(options) = &element.options {
                    validate_person_options(options)?;
                }
                validate_person_initial_option(
                    "select_person",
                    element.initial_option.as_deref(),
                    element.options.as_deref(),
                )?;
                Ok(())
            }
            Element::MultiSelectPerson(element) => {
                validate_control(&element.control)?;
                if let Some(options) = &element.options {
                    validate_person_options(options)?;
                }
                validate_person_selected_values(
                    "multi_select_person",
                    element.selected_values.as_deref(),
                    element.options.as_deref(),
                )?;
                Ok(())
            }
            Element::DatePicker(element) => {
                validate_control(&element.control)?;
                if element.initial_date.is_none() && element.control.placeholder.is_none() {
                    return Err(ValidationError::MissingPickerValue("date_picker"));
                }
                if let Some(value) = element.initial_date.as_deref()
                    && !valid_date(value)
                {
                    return Err(ValidationError::InvalidPickerInitialValue(
                        "date_picker",
                        value.to_string(),
                    ));
                }
                Ok(())
            }
            Element::PickerTime(element) => {
                validate_control(&element.control)?;
                if element.initial_time.is_none() && element.control.placeholder.is_none() {
                    return Err(ValidationError::MissingPickerValue("picker_time"));
                }
                if let Some(value) = element.initial_time.as_deref()
                    && !valid_time(value)
                {
                    return Err(ValidationError::InvalidPickerInitialValue(
                        "picker_time",
                        value.to_string(),
                    ));
                }
                Ok(())
            }
            Element::PickerDatetime(element) => {
                validate_control(&element.control)?;
                if element.initial_datetime.is_none() && element.control.placeholder.is_none() {
                    return Err(ValidationError::MissingPickerValue("picker_datetime"));
                }
                if let Some(value) = element.initial_datetime.as_deref() {
                    let (date, time) = value.split_once(' ').unwrap_or_default();
                    if !valid_date(date) || !valid_time(time) {
                        return Err(ValidationError::InvalidPickerInitialValue(
                            "picker_datetime",
                            value.to_string(),
                        ));
                    }
                }
                Ok(())
            }
            Element::SelectImg(element) => {
                validate_image_select(element)?;
                if element.multi_select == Some(true) && !in_form {
                    return Err(ValidationError::MultiSelectImageOutsideForm);
                }
                if element.can_preview.is_some() && !in_form {
                    return Err(ValidationError::ImagePreviewOutsideForm);
                }
                if element.options.is_empty() {
                    return Err(ValidationError::EmptyOptions("select_img"));
                }
                Ok(())
            }
            Element::Checker(element) => {
                validate_checker(element)?;
                if let Some(button_area) = &element.button_area
                    && button_area.buttons.len() > 3
                {
                    return Err(ValidationError::TooManyCheckerButtons(
                        button_area.buttons.len(),
                    ));
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod diagnostic_path_tests;
