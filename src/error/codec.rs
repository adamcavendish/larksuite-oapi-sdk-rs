use std::io;

use base64::DecodeError;
use serde_json::error::Category;

use super::LarkError;
use crate::resp::ApiResp;

/// An I/O failure stripped of the path, OS message, and nested error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
#[error("{kind:?} (OS code {os_code:?})")]
pub struct IoError {
    /// Portable I/O classification.
    pub kind: io::ErrorKind,
    /// Raw operating-system code when one was reported.
    pub os_code: Option<i32>,
}

impl IoError {
    pub(crate) fn extract(error: &io::Error) -> Self {
        Self {
            kind: error.kind(),
            os_code: error.raw_os_error(),
        }
    }
}

impl From<io::Error> for LarkError {
    fn from(error: io::Error) -> Self {
        Self::Io(IoError::extract(&error))
    }
}

/// Phase of JSON processing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum JsonPhase {
    /// Converting an SDK or caller value into JSON.
    Encode,
    /// Converting JSON into the requested type.
    Decode,
}

/// Classification independent of parser messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum JsonCategory {
    /// Underlying reader or writer failed.
    Io,
    /// Malformed JSON.
    Syntax,
    /// The value and its target type are incompatible.
    Data,
    /// Input ended inside a JSON value.
    Eof,
}

/// A JSON conversion failure without source text or parser messages.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
#[error("JSON {phase:?} failed ({category:?}, line {line:?}, column {column:?}){}", super::response_diagnostics(.status, .log_id.as_deref()))]
pub struct JsonError {
    /// Whether the SDK was reading or writing JSON.
    pub phase: JsonPhase,
    /// Stable failure category.
    pub category: JsonCategory,
    /// One-based line when available and safe to report.
    pub line: Option<usize>,
    /// Column when available and safe to report.
    pub column: Option<usize>,
    /// Actual HTTP response status, when this failure occurred on a response.
    pub status: Option<u16>,
    /// Diagnostic identifier when available.
    pub log_id: Option<String>,
}

impl JsonError {
    pub(crate) fn encode(error: serde_json::Error) -> Self {
        Self::extract(JsonPhase::Encode, error)
    }

    pub(crate) fn decode(error: serde_json::Error) -> Self {
        Self::extract(JsonPhase::Decode, error)
    }

    fn extract(phase: JsonPhase, error: serde_json::Error) -> Self {
        Self {
            phase,
            category: match error.classify() {
                Category::Io => JsonCategory::Io,
                Category::Syntax => JsonCategory::Syntax,
                Category::Data => JsonCategory::Data,
                Category::Eof => JsonCategory::Eof,
            },
            line: (error.line() != 0).then_some(error.line()),
            column: (error.line() != 0).then_some(error.column()),
            status: None,
            log_id: None,
        }
    }

    pub(crate) fn redacted(mut self) -> Self {
        self.line = None;
        self.column = None;
        self.log_id = None;
        self.status = None;
        self
    }

    pub(crate) fn response(mut self, response: &ApiResp) -> Self {
        self.status = Some(response.status_code);
        self.log_id = response.diagnostic_id().map(str::to_owned);
        self
    }
}

impl LarkError {
    // aioduct places a serialization error in Other at the JSON request boundary.
    pub(crate) fn request_json(error: aioduct::Error) -> Self {
        match error {
            aioduct::Error::Other(source) => match source.downcast::<serde_json::Error>() {
                Ok(error) => Self::json_encode(*error),
                Err(source) => aioduct::Error::Other(source).into(),
            },
            other => other.into(),
        }
    }

    pub(crate) fn json_encode(error: serde_json::Error) -> Self {
        Self::Json(JsonError::encode(error))
    }

    pub(crate) fn json_decode(error: serde_json::Error) -> Self {
        Self::Json(JsonError::decode(error))
    }
}

/// Invalid Base64 syntax. The offending bytes are never retained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Base64Failure {
    /// A byte outside the encoding alphabet.
    InvalidByte,
    /// An invalid number of input bytes.
    InvalidLength,
    /// Nonzero trailing bits in the final symbol.
    InvalidLastSymbol,
    /// Missing or misplaced padding.
    InvalidPadding,
}

impl From<DecodeError> for LarkError {
    fn from(error: DecodeError) -> Self {
        Self::InvalidBase64(match error {
            DecodeError::InvalidByte(..) => Base64Failure::InvalidByte,
            DecodeError::InvalidLength(_) => Base64Failure::InvalidLength,
            DecodeError::InvalidLastSymbol(..) => Base64Failure::InvalidLastSymbol,
            DecodeError::InvalidPadding => Base64Failure::InvalidPadding,
        })
    }
}
