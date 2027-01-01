use std::borrow::Cow;

use super::LarkError;

/// Why a request failed validation before submission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParameterKind {
    /// Required input is missing or blank.
    Missing,
    /// The input does not match the expected syntax or shape.
    Invalid,
    /// An amount, length, or time is outside its allowed range.
    OutOfRange,
    /// Supplied options cannot be used together.
    Conflict,
    /// The selected operation does not support this option.
    Unsupported,
}

/// Local validation failure. The SDK records the field and rule, never the input.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
#[error("{requirement}")]
pub struct ParameterError {
    /// Field name or group of related fields.
    pub field: &'static str,
    /// Reason independent of display wording.
    pub kind: ParameterKind,
    /// Human-readable requirement, possibly including a list position or limit.
    pub requirement: Cow<'static, str>,
}

impl LarkError {
    /// Report a missing field without including its value.
    pub fn missing_parameter(field: &'static str) -> Self {
        Self::missing(field, format!("{field} is required"))
    }

    /// Report an invalid field without including its value.
    pub fn invalid_parameter(field: &'static str) -> Self {
        Self::invalid(field, format!("invalid {field}"))
    }

    pub(crate) fn missing(field: &'static str, requirement: impl Into<Cow<'static, str>>) -> Self {
        Self::parameter(field, ParameterKind::Missing, requirement)
    }

    pub(crate) fn invalid(field: &'static str, requirement: impl Into<Cow<'static, str>>) -> Self {
        Self::parameter(field, ParameterKind::Invalid, requirement)
    }

    pub(crate) fn out_of_range(
        field: &'static str,
        requirement: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self::parameter(field, ParameterKind::OutOfRange, requirement)
    }

    pub(crate) fn conflict(field: &'static str, requirement: impl Into<Cow<'static, str>>) -> Self {
        Self::parameter(field, ParameterKind::Conflict, requirement)
    }

    pub(crate) fn unsupported(
        field: &'static str,
        requirement: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self::parameter(field, ParameterKind::Unsupported, requirement)
    }

    fn parameter(
        field: &'static str,
        kind: ParameterKind,
        requirement: impl Into<Cow<'static, str>>,
    ) -> Self {
        Self::IllegalParam(ParameterError {
            field,
            kind,
            requirement: requirement.into(),
        })
    }
}
