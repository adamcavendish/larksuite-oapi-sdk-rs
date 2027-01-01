//! Published templates for IM, card callbacks and CardKit.
//!
//! Bindings are serialized when supplied. The same checked snapshot is used
//! for every transport, even if the application's serializer is stateful.

use std::fmt;
use std::marker::PhantomData;

use serde::Serialize;
use serde_json::{Map, Value};

use super::SendReadyCard;
use crate::{JsonValue, LarkError};

/// Named bindings for a published template or an existing template instance.
#[derive(Clone, Serialize)]
#[serde(transparent)]
pub struct TemplateVariables(JsonValue);

impl fmt::Debug for TemplateVariables {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TemplateVariables")
            .finish_non_exhaustive()
    }
}

impl TemplateVariables {
    /// Check a dynamic JSON object. Values may contain any JSON, including null.
    pub fn new(value: JsonValue) -> Result<Self, LarkError> {
        let object = value.as_object().ok_or(LarkError::InvalidParameter {
            field: "template_variable",
            requirement: "template bindings must be an object",
        })?;
        for key in object.keys() {
            validate_non_empty("template variable name", key)?;
        }
        Ok(Self(value))
    }

    /// Serialize an application's binding object once, before any request.
    pub fn from_serializable(value: impl Serialize) -> Result<Self, LarkError> {
        let value =
            JsonValue::from_serializable(value).map_err(|_| LarkError::CardSerialization {
                field: "template_variable",
            })?;
        Self::new(value)
    }

    /// Inspect the checked bindings.
    pub fn as_json(&self) -> &JsonValue {
        &self.0
    }

    /// Consume the wrapper and return the bindings.
    pub fn into_json(self) -> JsonValue {
        self.0
    }
}

/// An interactive message that references a published Card Builder template.
///
/// `T` identifies the application type that produced the checked bindings.
/// Only the serialized snapshot is retained. Omitting the version selects
/// the latest published version, which may change between requests.
#[derive(Serialize)]
#[must_use]
pub struct TemplateMessage<T = JsonValue> {
    #[serde(rename = "type")]
    message_type: &'static str,
    data: TemplateData,
    #[serde(skip)]
    source: PhantomData<fn() -> T>,
}

// The caller's serialized type is a marker. Cloning or inspecting the checked
// message must not require a Clone or Debug implementation on the source.
impl<T> Clone for TemplateMessage<T> {
    fn clone(&self) -> Self {
        Self {
            message_type: self.message_type,
            data: self.data.clone(),
            source: PhantomData,
        }
    }
}

impl<T> fmt::Debug for TemplateMessage<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TemplateMessage")
            .field("data", &self.data)
            .finish()
    }
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct TemplateData {
    template_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    template_version_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    template_variable: Option<TemplateVariables>,
}

impl TemplateMessage<JsonValue> {
    /// Reference a nonblank Card Builder template ID.
    pub fn new(template_id: impl Into<String>) -> Result<Self, LarkError> {
        let template_id = template_id.into();
        validate_non_empty("template_id", &template_id)?;
        Ok(Self {
            message_type: "template",
            data: TemplateData {
                template_id,
                template_version_name: None,
                template_variable: None,
            },
            source: PhantomData,
        })
    }

    /// Set the complete object of dynamic bindings.
    pub fn template_variables(
        mut self,
        variables: impl Into<JsonValue>,
    ) -> Result<Self, LarkError> {
        self.data.template_variable = Some(TemplateVariables::new(variables.into())?);
        Ok(self)
    }

    /// Replace dynamic bindings with a caller-defined variable object.
    pub fn typed_variables<T: Serialize>(
        mut self,
        variables: T,
    ) -> Result<TemplateMessage<T>, LarkError> {
        self.data.template_variable = Some(TemplateVariables::from_serializable(variables)?);
        Ok(TemplateMessage {
            message_type: self.message_type,
            data: self.data,
            source: PhantomData,
        })
    }

    /// Add or replace one named template-variable binding.
    pub fn template_variable(
        mut self,
        name: impl Into<String>,
        value: impl Into<JsonValue>,
    ) -> Result<Self, LarkError> {
        let name = name.into();
        validate_non_empty("template variable name", &name)?;
        let mut variables = self
            .data
            .template_variable
            .take()
            .map(|variables| variables.into_json().into_value())
            .unwrap_or_else(|| Value::Object(Map::new()));
        // All constructors require an object and the only mutation is this insertion.
        variables
            .as_object_mut()
            .expect("checked template object")
            .insert(name, value.into().into_value());
        self.data.template_variable = Some(TemplateVariables(variables.into()));
        Ok(self)
    }
}

impl<T> TemplateMessage<T> {
    /// Construct a message with a caller-defined variable object.
    pub fn with_variables(template_id: impl Into<String>, variables: T) -> Result<Self, LarkError>
    where
        T: Serialize,
    {
        TemplateMessage::new(template_id)?.typed_variables(variables)
    }

    /// Pin the published template version. Whitespace alone is invalid.
    pub fn template_version_name(
        mut self,
        version_name: impl Into<String>,
    ) -> Result<Self, LarkError> {
        let version_name = version_name.into();
        validate_non_empty("template_version_name", &version_name)?;
        self.data.template_version_name = Some(version_name);
        Ok(self)
    }

    /// Return the serialized IM `interactive` message content.
    pub fn to_content(&self) -> Result<String, LarkError> {
        self.encoded_content()
    }

    pub(super) fn data(&self) -> &TemplateData {
        &self.data
    }

    pub(crate) fn into_data(self) -> TemplateData {
        self.data
    }
}

fn validate_non_empty(field: &'static str, value: &str) -> Result<(), LarkError> {
    if value.trim().is_empty() {
        return Err(LarkError::InvalidParameter {
            field,
            requirement: "must not be blank",
        });
    }
    Ok(())
}
