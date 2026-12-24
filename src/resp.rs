use http::HeaderMap;
use http::header::CONTENT_LENGTH;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::constants::{
    HTTP_HEADER_KEY_LOG_ID, HTTP_HEADER_KEY_REQUEST_ID, HTTP_HEADER_REQUEST_ID,
};
use crate::error::LarkError;

/// Raw HTTP response from the Lark API.
#[derive(Debug, Clone)]
pub struct ApiResp {
    pub status_code: u16,
    pub header: HeaderMap,
    pub raw_body: Vec<u8>,
}

pub(crate) fn diagnostic_header_id(headers: &HeaderMap) -> Option<&str> {
    [
        HTTP_HEADER_KEY_LOG_ID,
        HTTP_HEADER_KEY_REQUEST_ID,
        HTTP_HEADER_REQUEST_ID,
    ]
    .into_iter()
    .filter_map(|name| headers.get(name)?.to_str().ok())
    .find(|id| !id.trim().is_empty())
}

impl ApiResp {
    fn http_status(&self) -> http::StatusCode {
        http::StatusCode::from_u16(self.status_code)
            .unwrap_or(http::StatusCode::INTERNAL_SERVER_ERROR)
    }

    /// Return an HTTP error for a non-2xx status without reading the body.
    ///
    /// Call this before saving a download. This checks only the HTTP status,
    /// so a successful JSON file is never interpreted as a Lark API envelope.
    pub fn check_status(&self) -> Result<(), LarkError> {
        let status = self.http_status();
        if status.is_success() {
            Ok(())
        } else {
            Err(aioduct::Error::Status(status).into())
        }
    }

    pub fn request_id(&self) -> Option<&str> {
        self.header
            .get(HTTP_HEADER_KEY_REQUEST_ID)
            .or_else(|| self.header.get(HTTP_HEADER_REQUEST_ID))
            .and_then(|v| v.to_str().ok())
    }

    pub fn log_id(&self) -> Option<&str> {
        self.header
            .get(HTTP_HEADER_KEY_LOG_ID)
            .and_then(|v| v.to_str().ok())
    }

    pub(crate) fn diagnostic_id(&self) -> Option<&str> {
        diagnostic_header_id(&self.header)
    }

    pub(crate) fn invalid_sensitive_response(&self, resource: &str, reason: &str) -> LarkError {
        let status = self.status_code;
        let mut message = format!("{resource} response (HTTP {status}): {reason}");
        if let Some(id) = self.diagnostic_id() {
            message.push_str(&format!(" (request ID: {id})"));
        }
        LarkError::Http(aioduct::Error::Other(Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            message,
        ))))
    }

    pub fn content_length(&self) -> Option<u64> {
        self.header
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse().ok())
    }

    pub fn file_name_by_header(&self) -> Option<String> {
        let disposition = self.header.get("Content-Disposition")?;
        let val = disposition.to_str().ok()?;
        for part in val.split(';') {
            let part = part.trim();
            if let Some(rest) = part.strip_prefix("filename=") {
                let name = rest.trim_matches('"');
                return Some(name.to_string());
            }
        }
        None
    }

    pub(crate) fn decode_json<T: DeserializeOwned>(&self) -> Result<RawResponse<T>, LarkError> {
        #[derive(Deserialize)]
        struct Envelope<'a> {
            #[serde(flatten)]
            code_error: CodeError,
            #[serde(borrow)]
            data: Option<&'a RawValue>,
        }

        let status = self.http_status();
        let envelope = match serde_json::from_slice::<Envelope<'_>>(&self.raw_body) {
            Ok(mut envelope) if !envelope.code_error.success() => {
                if let Some(log_id) = self.log_id().filter(|id| !id.is_empty()) {
                    let info = envelope
                        .code_error
                        .error
                        .get_or_insert_with(Default::default);
                    if info.log_id.as_deref().is_none_or(str::is_empty) {
                        info.log_id = Some(log_id.to_owned());
                    }
                }
                return Err(envelope.code_error.into());
            }
            _ if !status.is_success() => return Err(aioduct::Error::Status(status).into()),
            result => result?,
        };
        Ok(RawResponse {
            code_error: envelope.code_error,
            data: envelope
                .data
                .map(|data| serde_json::from_str(data.get()))
                .transpose()?,
        })
    }
}

/// Lark API business-level error returned in the JSON response body.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CodeError {
    pub code: i64,
    #[serde(default)]
    pub msg: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CodeErrorInfo>,
}

impl CodeError {
    pub fn success(&self) -> bool {
        self.code == 0
    }

    /// The nonempty server-rendered diagnostic, falling back to the original
    /// top-level [`Self::msg`]. Whitespace is preserved, not trimmed.
    ///
    /// This does not change the error code or [`Self::success`].
    pub fn effective_message(&self) -> &str {
        self.error
            .as_ref()
            .and_then(|error| error.message.as_deref())
            .filter(|message| !message.is_empty())
            .unwrap_or(&self.msg)
    }
}

impl std::fmt::Display for CodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "code: {}, msg: {}", self.code, self.effective_message())?;
        if let Some(ref err) = self.error
            && let Some(ref log_id) = err.log_id
        {
            write!(f, ", log_id: {log_id}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CodeError {}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CodeErrorInfo {
    /// Server-rendered diagnostic. Missing, null, or non-string values decode
    /// as `None`; an empty string is retained but is not an effective message.
    #[serde(
        default,
        deserialize_with = "deserialize_error_message",
        skip_serializing_if = "Option::is_none"
    )]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub troubleshooter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Vec<CodeErrorDetail>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_violations: Option<Vec<CodeErrorPermissionViolation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field_violations: Option<Vec<CodeErrorFieldViolation>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub helps: Option<Vec<CodeErrorHelp>>,
}

fn deserialize_error_message<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match serde_json::Value::deserialize(deserializer)? {
        serde_json::Value::String(message) => Some(message),
        _ => None,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CodeErrorDetail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CodeErrorPermissionViolation {
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub violation_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CodeErrorFieldViolation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CodeErrorHelp {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: serde::de::DeserializeOwned"))]
#[non_exhaustive]
pub struct RawResponse<T> {
    #[serde(flatten)]
    pub code_error: CodeError,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
}
