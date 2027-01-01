//! Versioned interactive cards.
//!
//! Compose an editable [Card JSON 1.0](v1) or [Card JSON 2.0](v2) card, then
//! validate it before sending. Published [templates](template) and [CardKit
//! entities](cardkit::CardEntityMessage) have distinct wire envelopes.
//!
//! ```rust
//! use larksuite_oapi_sdk_rs::card::v1::{Card, CardDocument, Div, Element, Header, Text};
//!
//! let document = CardDocument::new(Card::new()
//!     .header(Header::new("Hello"))
//!     .element(Element::Div(Div::new(Text::lark_md("**world**")))))?;
//! # Ok::<(), larksuite_oapi_sdk_rs::card::v1::ValidationError>(())
//! ```

use serde::{Deserialize, Serialize};

use crate::{JsonError, JsonValue, LarkError};

pub mod cardkit;
mod diagnostic;
pub mod template;
pub mod v1;
pub mod v2;

pub use diagnostic::{CardValidationError, ValidationDiagnostic};

fn serialize_field(field: &'static str, value: impl Serialize) -> Result<JsonValue, LarkError> {
    serde_json::to_value(value)
        .map(JsonValue::from)
        .map_err(|error| LarkError::CardSerialization {
            field,
            source: JsonError::encode(error).redacted(),
        })
}

mod sealed {
    pub trait Sealed {}
}

/// Content accepted by IM's interactive message creation and reply operations.
///
/// Implemented only for validated Card JSON documents, published templates
/// and existing CardKit entities. See [`PatchableCard`] for message updates.
pub trait SendReadyCard: sealed::Sealed + Serialize {
    /// Encode the IM `content` string. The platform also counts expanded
    /// template data and styling, which cannot be measured locally.
    fn encoded_content(&self) -> Result<String, LarkError> {
        let content = serde_json::to_string(self).map_err(LarkError::json_encode)?;
        if content.len() > 30 * 1024 {
            return Err(LarkError::out_of_range(
                "content",
                "encoded interactive content must be at most 30 KiB",
            ));
        }
        Ok(content)
    }
}

/// Replacement content for IM's shared-card PATCH operation.
///
/// Lark also requires the original card to be shared, sent within the last
/// 14 days by the same identity, and eligible for an update. The server
/// checks these conditions and the sharing configuration of templates.
pub trait PatchableCard: SendReadyCard {
    /// Encode replacement content after checking transport-specific rules.
    fn patch_content(&self) -> Result<String, LarkError> {
        self.encoded_content()
    }
}

impl sealed::Sealed for v1::CardDocument {}
impl sealed::Sealed for v2::CardDocument {}
impl<T> sealed::Sealed for template::TemplateMessage<T> {}
impl sealed::Sealed for cardkit::CardEntityMessage {}

impl SendReadyCard for v1::CardDocument {}
impl SendReadyCard for v2::CardDocument {}
impl<T> SendReadyCard for template::TemplateMessage<T> {}
impl SendReadyCard for cardkit::CardEntityMessage {}

impl PatchableCard for v1::CardDocument {
    fn patch_content(&self) -> Result<String, LarkError> {
        if self
            .card()
            .config
            .as_ref()
            .and_then(|config| config.update_multi)
            != Some(true)
        {
            return Err(LarkError::invalid(
                "config.update_multi",
                "a shared replacement card is required",
            ));
        }
        self.encoded_content()
    }
}
impl PatchableCard for v2::CardDocument {}
impl<T> PatchableCard for template::TemplateMessage<T> {}

/// A validated raw card for a callback that preserves the original card version.
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum RawCard {
    /// A validated Card JSON 1.0 document.
    V1(v1::CardDocument),
    /// A validated Card JSON 2.0 document.
    V2(v2::CardDocument),
}

impl From<&v1::CardDocument> for RawCard {
    fn from(document: &v1::CardDocument) -> Self {
        Self::V1(document.clone())
    }
}

impl From<&v2::CardDocument> for RawCard {
    fn from(document: &v2::CardDocument) -> Self {
        Self::V2(document.clone())
    }
}

fn valid_link(
    url: Option<&str>,
    android: Option<&str>,
    ios: Option<&str>,
    pc: Option<&str>,
) -> bool {
    let present = |value: &str| !value.trim().is_empty();
    url.is_some_and(present)
        || [android, ios, pc]
            .into_iter()
            .all(|link| link.is_some_and(present))
}

/// Header templates supported by Feishu interactive cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateColor {
    Default,
    Blue,
    Wathet,
    Turquoise,
    Green,
    Yellow,
    Orange,
    Red,
    Carmine,
    Violet,
    Purple,
    Indigo,
    Grey,
}
