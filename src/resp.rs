use http::HeaderMap;
use http::header::CONTENT_LENGTH;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::constants::{
    HTTP_HEADER_KEY_LOG_ID, HTTP_HEADER_KEY_REQUEST_ID, HTTP_HEADER_REQUEST_ID,
};
use crate::error::{JsonError, LarkError, OAuthRejection, ResponseFieldFailure};
use crate::transport::SensitiveResource;

/// Raw HTTP response from the Lark API.
#[derive(Clone)]
pub struct ApiResp {
    pub status_code: u16,
    pub header: HeaderMap,
    pub raw_body: Vec<u8>,
}

redacted_debug!(ApiResp, status_code);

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
    /// Return an HTTP error for a non-2xx status without reading the body.
    ///
    /// Call this before saving a download. A successful JSON file is never
    /// interpreted as an OpenAPI envelope.
    pub fn check_status(&self) -> Result<(), LarkError> {
        if (200..300).contains(&self.status_code) {
            Ok(())
        } else {
            Err(self.status_error())
        }
    }

    pub fn request_id(&self) -> Option<&str> {
        [HTTP_HEADER_KEY_REQUEST_ID, HTTP_HEADER_REQUEST_ID]
            .into_iter()
            .filter_map(|name| self.header.get(name)?.to_str().ok())
            .find(|id| !id.trim().is_empty())
    }

    pub fn log_id(&self) -> Option<&str> {
        self.header
            .get(HTTP_HEADER_KEY_LOG_ID)
            .and_then(|v| v.to_str().ok())
            .filter(|id| !id.trim().is_empty())
    }

    pub(crate) fn diagnostic_id(&self) -> Option<&str> {
        diagnostic_header_id(&self.header)
    }

    /// Report an absent or null field, retaining only safe response diagnostics.
    pub fn missing_field(&self, field: &'static str) -> LarkError {
        LarkError::MissingResponseField {
            field,
            status: Some(self.status_code),
            log_id: self.diagnostic_id().map(str::to_owned),
        }
    }

    /// Report an invalid or conflicting field without retaining its value.
    pub fn invalid_field(&self, field: &'static str, reason: ResponseFieldFailure) -> LarkError {
        LarkError::InvalidResponseField {
            field,
            reason,
            status: Some(self.status_code),
            log_id: self.diagnostic_id().map(str::to_owned),
        }
    }

    pub(crate) fn dpop_grant_error(&self, reason: crate::DPoPError) -> LarkError {
        LarkError::DPoPGrant {
            reason,
            status: Some(self.status_code),
            log_id: self.diagnostic_id().map(str::to_owned),
        }
    }

    pub(crate) fn decode_private<T: DeserializeOwned>(&self) -> Result<T, LarkError> {
        serde_json::from_slice(&self.raw_body)
            .map_err(|error| JsonError::decode(error).redacted().response(self).into())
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
        self.decode_json_for(None)
    }

    pub(crate) fn decode_json_for<T: DeserializeOwned>(
        &self,
        sensitive: Option<SensitiveResource>,
    ) -> Result<RawResponse<T>, LarkError> {
        let decode_error = |error| {
            let json = JsonError::decode(error).response(self);
            match sensitive {
                Some(resource) => resource.redact_error(self, json.into()),
                None => json.into(),
            }
        };
        // A business rejection takes precedence over both HTTP status and an
        // incompatible success payload. Ignore malformed optional diagnostics
        // only on rejection, where the numeric signal is more important.
        let envelope = match serde_json::from_slice::<Envelope<'_>>(&self.raw_body) {
            Ok(envelope) if envelope.code != 0 => {
                return Err(envelope.rejection(self, sensitive).into());
            }
            _ if !(200..300).contains(&self.status_code) => {
                let error = self.status_error();
                return Err(match sensitive {
                    Some(resource) => resource.redact_error(self, error),
                    None => error,
                });
            }
            result => result.map_err(decode_error)?,
        };
        let code_error = if sensitive.is_some() {
            CodeError::default()
        } else {
            envelope.public_diagnostics(self)?
        };
        Ok(RawResponse {
            code_error,
            data: envelope
                .data
                .map(|data| serde_json::from_str(data.get()))
                .transpose()
                .map_err(decode_error)?,
        })
    }

    /// The transport only inspects codes for token refresh. It must not
    /// deserialize the platform's message on a private route.
    pub(crate) fn token_rejection(
        &self,
        sensitive: Option<SensitiveResource>,
    ) -> Option<CodeError> {
        let envelope: Envelope<'_> = serde_json::from_slice(&self.raw_body).ok()?;
        (envelope.code != 0).then(|| envelope.rejection(self, sensitive))
    }

    /// Read a business rejection without interpreting the success payload.
    pub(crate) fn private_rejection(&self, operation: &'static str) -> Option<CodeError> {
        let envelope: Envelope<'_> = serde_json::from_slice(&self.raw_body).ok()?;
        if envelope.code == 0 {
            return None;
        }
        let mut error = CodeError::new(envelope.code, operation);
        if let Some(id) = self
            .diagnostic_id()
            .map(str::to_owned)
            .or_else(|| envelope.body_id())
        {
            error = error.with_log_id(id);
        }
        error.status = Some(self.status_code);
        Some(error)
    }
}

// Keep messages and data borrowed until the numeric code and request policy
// establish which fields may be decoded.
#[derive(Deserialize)]
struct Envelope<'a> {
    code: i64,
    #[serde(borrow)]
    msg: Option<&'a RawValue>,
    #[serde(borrow)]
    error: Option<&'a RawValue>,
    #[serde(borrow)]
    data: Option<&'a RawValue>,
    #[serde(borrow)]
    log_id: Option<&'a RawValue>,
}

impl Envelope<'_> {
    fn body_id(&self) -> Option<String> {
        #[derive(Deserialize)]
        struct Diagnostics {
            log_id: Option<String>,
        }
        let root = self
            .log_id
            .and_then(|raw| serde_json::from_str::<String>(raw.get()).ok());
        root.filter(|id| !id.trim().is_empty()).or_else(|| {
            let info = serde_json::from_str::<Diagnostics>(self.error?.get()).ok()?;
            info.log_id.filter(|id| !id.trim().is_empty())
        })
    }

    fn public_diagnostics(&self, response: &ApiResp) -> Result<CodeError, LarkError> {
        let decode_error = |error| JsonError::decode(error).response(response);
        Ok(CodeError {
            code: self.code,
            msg: self
                .msg
                .map(|raw| serde_json::from_str(raw.get()))
                .transpose()
                .map_err(decode_error)?
                .unwrap_or_default(),
            error: self
                .error
                .map(|raw| serde_json::from_str(raw.get()))
                .transpose()
                .map_err(decode_error)?,
            ..Default::default()
        })
    }

    fn rejection(&self, response: &ApiResp, sensitive: Option<SensitiveResource>) -> CodeError {
        if let Some(resource) = sensitive {
            return resource.rejection(response, self.code, self.body_id().as_deref());
        }
        // A new or malformed optional field must not hide a valid rendered
        // message. Recover the message independently of the log ID and code.
        #[derive(Deserialize)]
        struct RenderedMessage {
            message: Option<String>,
        }
        let msg = self
            .msg
            .and_then(|raw| serde_json::from_str::<String>(raw.get()).ok())
            .unwrap_or_default();
        let mut error = CodeError::new(self.code, msg);
        error.error = self.error.and_then(|raw| {
            serde_json::from_str::<CodeErrorInfo>(raw.get())
                .ok()
                .or_else(|| {
                    let message = serde_json::from_str::<RenderedMessage>(raw.get())
                        .ok()?
                        .message?;
                    Some(CodeErrorInfo {
                        message: Some(message),
                        ..Default::default()
                    })
                })
        });
        if error.log_id().is_none()
            && let Some(id) = self.body_id()
        {
            error = error.with_log_id(id);
        }
        error.attach_response(response);
        error
    }
}

/// Lark API business-level error returned in a JSON envelope.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[non_exhaustive]
#[error("code: {code}, msg: {}{}", self.effective_message(), self.log_suffix())]
pub struct CodeError {
    /// Numeric business code, independent of the HTTP status.
    pub code: i64,
    /// Top-level message, or a fixed SDK description on sensitive routes.
    #[serde(default)]
    pub msg: String,
    /// Optional structured diagnostics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CodeErrorInfo>,
    /// Actual HTTP status when this error came from an SDK request.
    #[serde(skip)]
    pub status: Option<u16>,
    /// Recognized OAuth rejection on a credential exchange.
    #[serde(skip)]
    pub oauth_rejection: Option<OAuthRejection>,
    /// Only the logical resource route can establish that a submission is pending.
    #[serde(skip)]
    pub(crate) pending_delivery: bool,
}

impl CodeError {
    /// Construct a business error without HTTP metadata.
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            msg: message.into(),
            ..Default::default()
        }
    }

    /// Attach a nonblank diagnostic ID to this error.
    #[must_use]
    pub fn with_log_id(mut self, id: impl Into<String>) -> Self {
        let id = id.into();
        if !id.trim().is_empty() {
            self.error.get_or_insert_with(Default::default).log_id = Some(id);
        }
        self
    }

    pub(crate) fn attach_response(&mut self, response: &ApiResp) {
        self.status = Some(response.status_code);
        if self.log_id().is_none() {
            if let Some(id) = response.diagnostic_id() {
                self.error.get_or_insert_with(Default::default).log_id = Some(id.to_owned());
            } else if let Some(error) = &mut self.error {
                error.log_id = None;
            }
        }
    }

    /// A nonblank diagnostic ID when available.
    pub fn log_id(&self) -> Option<&str> {
        self.error
            .as_ref()?
            .log_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
    }

    fn log_suffix(&self) -> String {
        self.log_id()
            .map(|id| format!(", log_id: {id}"))
            .unwrap_or_default()
    }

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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CodeErrorDetail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CodeErrorPermissionViolation {
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub violation_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CodeErrorFieldViolation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CodeErrorHelp {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: serde::de::DeserializeOwned"))]
#[non_exhaustive]
pub struct RawResponse<T> {
    #[serde(flatten)]
    pub code_error: CodeError,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
}

impl<T> std::fmt::Debug for RawResponse<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RawResponse")
            .field("code", &self.code_error.code)
            .finish_non_exhaustive()
    }
}
