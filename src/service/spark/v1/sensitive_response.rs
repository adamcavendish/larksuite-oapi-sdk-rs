use serde::Deserialize;
use serde_json::Value;

use crate::error::LarkError;
use crate::resp::ApiResp;
use crate::transport::SensitiveResource;

pub(super) fn required_segment<'a>(name: &str, value: &'a str) -> Result<&'a str, LarkError> {
    let value = value.trim();
    if matches!(value, "" | "." | "..") {
        return Err(LarkError::IllegalParam(format!(
            "{name} must be a nonempty ID"
        )));
    }
    Ok(value)
}

#[derive(Deserialize)]
struct Envelope {
    code: i64,
    data: Option<Value>,
    error: Option<Value>,
}

pub(super) fn decode_response<T: serde::de::DeserializeOwned>(
    resource: SensitiveResource,
    response: &ApiResp,
) -> Result<Option<T>, LarkError> {
    let envelope = serde_json::from_slice::<Envelope>(&response.raw_body)
        .map_err(|_| invalid_response(resource, response, "invalid response envelope"))?;
    if envelope.code != 0 {
        let body_log_id = envelope
            .error
            .as_ref()
            .and_then(|error| error.get("log_id"))
            .and_then(Value::as_str)
            .filter(|id| !id.trim().is_empty());
        return Err(resource
            .rejection(response, envelope.code, body_log_id)
            .into());
    }
    if !(200..300).contains(&response.status_code) {
        return Err(invalid_response(
            resource,
            response,
            "unexpected HTTP status",
        ));
    }
    envelope
        .data
        .map(serde_json::from_value)
        .transpose()
        .map_err(|_| invalid_response(resource, response, "invalid response data"))
}

pub(super) fn invalid_response(
    resource: SensitiveResource,
    response: &ApiResp,
    reason: &str,
) -> LarkError {
    response.invalid_sensitive_response(resource.name(), reason)
}
