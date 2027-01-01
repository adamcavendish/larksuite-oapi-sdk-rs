use serde::de::DeserializeOwned;
use serde_path_to_error::Segment;

use crate::JsonValue;

/// A machine-readable rule and its location in an authored document.
///
/// A generic diagnostic obtained without a document may contain a `*`
/// collection index. The document constructors supply concrete pointers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code} at {path}")]
#[non_exhaustive]
pub struct ValidationDiagnostic {
    /// Stable identifier for programmatic handling.
    pub code: &'static str,
    /// JSON Pointer to the affected field or closest available container.
    pub path: String,
    /// The protocol rule that was violated.
    pub constraint: Option<String>,
    /// Closed values, a numeric range, or a minimal valid shape when useful.
    pub allowed_values: Option<Vec<String>>,
}

impl ValidationDiagnostic {
    pub(super) fn new(
        code: &'static str,
        path: impl Into<String>,
        constraint: impl Into<Option<String>>,
        allowed_values: Option<Vec<String>>,
    ) -> Self {
        Self {
            code,
            path: path.into(),
            constraint: constraint.into(),
            allowed_values,
        }
    }
}

/// The original, version-specific error together with its document location.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{error} at {location}", location = .diagnostic.path)]
#[non_exhaustive]
pub struct CardValidationError<E> {
    /// The typed rule violation.
    #[source]
    pub error: E,
    /// Diagnostic for that instance of the card.
    pub diagnostic: ValidationDiagnostic,
}

impl<E> CardValidationError<E> {
    pub(super) fn prefixed(mut self: Box<Self>, prefix: &str) -> Box<Self> {
        self.diagnostic.path.insert_str(0, prefix);
        self
    }

    pub(super) fn at(error: E, code: &'static str, path: String) -> Box<Self> {
        Box::new(Self {
            error,
            diagnostic: ValidationDiagnostic::new(code, path, Some(code.to_owned()), None),
        })
    }
}

// Serde reports struct fields and user-supplied map keys the same way. Keep
// only fixed protocol names and stop at the container of an unknown key.
fn schema_field(parent: &str, key: &str) -> Option<&'static str> {
    let fields: &[&'static str] = match parent {
        "" => &[
            "schema",
            "config",
            "card_link",
            "header",
            "body",
            "elements",
            "i18n_elements",
            "fallback",
        ],
        "/body" => &[
            "elements",
            "direction",
            "padding",
            "horizontal_spacing",
            "vertical_spacing",
            "horizontal_align",
            "vertical_align",
        ],
        "/config" => &[
            "update_multi",
            "enable_forward",
            "width_mode",
            "style",
            "streaming_mode",
            "streaming_config",
            "summary",
            "locales",
            "use_custom_translation",
            "enable_forward_interaction",
        ],
        "/header" => &[
            "title",
            "subtitle",
            "template",
            "text_tag_list",
            "i18n_text_tag_list",
            "icon",
            "padding",
        ],
        "/card_link" => &["url", "pc_url", "android_url", "ios_url"],
        "/config/summary" | "/header/title" | "/header/subtitle" => &["content", "i18n_content"],
        _ => return None,
    };
    fields.iter().copied().find(|field| *field == key)
}

/// Only retain the location, never the deserializer's rendering of application data.
pub(super) fn decode<T: DeserializeOwned, E>(
    value: JsonValue,
    error: E,
    code: &'static str,
) -> Result<T, Box<CardValidationError<E>>> {
    serde_path_to_error::deserialize(value.into_value()).map_err(|failure| {
        let mut path = String::new();
        for segment in failure.path() {
            match segment {
                Segment::Seq { index } => path.push_str(&format!("/{index}")),
                Segment::Map { key } => {
                    let Some(field) = schema_field(&path, key) else {
                        break;
                    };
                    path.push('/');
                    path.push_str(field);
                }
                // Serde-only variants and opaque keys have no JSON Pointer segment.
                Segment::Enum { .. } | Segment::Unknown => break,
            }
        }
        CardValidationError::at(error, code, path)
    })
}

pub(super) fn locale_name(locale: &impl serde::Serialize) -> String {
    // Locale enums contain only unit variants with known wire spellings.
    serde_json::to_value(locale)
        .expect("a locale is serializable")
        .as_str()
        .expect("a locale serializes to a string")
        .to_owned()
}
