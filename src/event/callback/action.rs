//! Interactive card actions preserve the original fields for application decoding.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::{EventError, JsonValue, LarkError};

/// Why a callback field could not be read. No variant contains application data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CallbackFieldIssue {
    /// A requested value or form field was absent.
    Missing,
    /// The field was explicitly null.
    Null,
    /// A control field had a type other than string.
    ExpectedString,
    /// A multi-select field had a type other than an array of strings.
    ExpectedStrings,
    /// A checkbox state had a type other than boolean.
    ExpectedBoolean,
    /// A form must be an object.
    ExpectedObject,
    /// An action value must be a string or an object.
    ExpectedStringOrObject,
    /// A supported wire value did not deserialize into the application type.
    Decode,
}

/// The exact action object delivered by a card callback.
///
/// Use [`Self::decode_value`] and [`Self::decode_form`] independently. All
/// views borrow the same data. Unknown controls and explicit nulls survive
/// serialization, and Debug hides the complete action.
#[derive(Clone, Default, PartialEq)]
pub struct CallbackAction(Arc<BTreeMap<String, JsonValue>>);

redacted_debug!(CallbackAction);

// Channel handlers and observers receive owned requests. Share the original
// controls and form data without requiring serde's global rc feature.
impl Serialize for CallbackAction {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.raw().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for CallbackAction {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeMap::deserialize(deserializer).map(|fields| Self(Arc::new(fields)))
    }
}

impl CallbackAction {
    /// Inspect every field, including unknown control extensions.
    pub fn raw(&self) -> &BTreeMap<String, JsonValue> {
        &self.0
    }

    /// Borrow the original value. Explicit null is distinct from absence.
    pub fn value(&self) -> Option<&JsonValue> {
        self.0.get("value")
    }

    /// Borrow the original form object, including invalid inputs and nulls.
    pub fn form_value(&self) -> Option<&JsonValue> {
        self.0.get("form_value")
    }

    /// Decode an object or string exactly once. A string is never parsed as
    /// another JSON document, even when it looks like one.
    pub fn decode_value<'a, T: Deserialize<'a>>(&'a self) -> Result<T, LarkError> {
        self.decode(
            "value",
            CallbackFieldIssue::ExpectedStringOrObject,
            |value| value.is_string() || value.is_object(),
        )
    }

    /// Decode a submitted form independently of the action value.
    pub fn decode_form<'a, T: Deserialize<'a>>(&'a self) -> Result<T, LarkError> {
        self.decode("form_value", CallbackFieldIssue::ExpectedObject, |value| {
            value.is_object()
        })
    }

    /// Return the control type, preserving unknown tags and empty strings.
    pub fn tag(&self) -> Result<Option<&str>, LarkError> {
        self.text("tag")
    }

    /// Return the name assigned to the activated control, if supplied.
    pub fn name(&self) -> Result<Option<&str>, LarkError> {
        self.text("name")
    }

    /// Return the selected value of a single-choice or date/time control.
    pub fn option(&self) -> Result<Option<&str>, LarkError> {
        self.text("option")
    }

    /// Return all selected values, including a deliberately cleared selection.
    pub fn options(&self) -> Result<Option<Vec<&str>>, LarkError> {
        const FIELD: &str = "options";
        let Some(value) = self.present(FIELD)? else {
            return Ok(None);
        };
        let invalid = || issue(FIELD, CallbackFieldIssue::ExpectedStrings);
        let options = value.as_array().ok_or_else(invalid)?;
        options
            .iter()
            .map(|item| item.as_str().ok_or_else(invalid))
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    /// Return input submitted outside a form. Empty text is retained.
    pub fn input_value(&self) -> Result<Option<&str>, LarkError> {
        self.text("input_value")
    }

    /// Return the user's timezone exactly as delivered.
    pub fn timezone(&self) -> Result<Option<&str>, LarkError> {
        self.text("timezone")
    }

    /// Return `Some(false)` when the user explicitly unchecked the control.
    pub fn checked(&self) -> Result<Option<bool>, LarkError> {
        self.present("checked")?
            .map(|value| {
                value
                    .as_bool()
                    .ok_or_else(|| issue("checked", CallbackFieldIssue::ExpectedBoolean))
            })
            .transpose()
    }

    fn present(&self, field: &'static str) -> Result<Option<&JsonValue>, LarkError> {
        match self.0.get(field) {
            Some(value) if value.is_null() => Err(issue(field, CallbackFieldIssue::Null)),
            value => Ok(value),
        }
    }

    fn text(&self, field: &'static str) -> Result<Option<&str>, LarkError> {
        self.present(field)?
            .map(|value| {
                value
                    .as_str()
                    .ok_or_else(|| issue(field, CallbackFieldIssue::ExpectedString))
            })
            .transpose()
    }

    fn decode<'a, T: Deserialize<'a>>(
        &'a self,
        field: &'static str,
        wrong_type: CallbackFieldIssue,
        accepts: fn(&JsonValue) -> bool,
    ) -> Result<T, LarkError> {
        let value = self
            .present(field)?
            .ok_or_else(|| issue(field, CallbackFieldIssue::Missing))?;
        if !accepts(value) {
            return Err(issue(field, wrong_type));
        }
        T::deserialize(value.as_value()).map_err(|_| issue(field, CallbackFieldIssue::Decode))
    }
}

fn issue(field: &'static str, reason: CallbackFieldIssue) -> LarkError {
    EventError::CallbackField { field, reason }.into()
}
