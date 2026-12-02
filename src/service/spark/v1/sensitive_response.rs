use serde::Deserialize;
use serde_json::Value;

use crate::error::LarkError;
use crate::resp::{ApiResp, CodeError, CodeErrorInfo};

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
    resource: &str,
    response: &ApiResp,
) -> Result<Option<T>, LarkError> {
    let envelope = serde_json::from_slice::<Envelope>(&response.raw_body)
        .map_err(|_| invalid_response(resource, response, "invalid response envelope"))?;
    if envelope.code != 0 {
        let body_log_id = envelope
            .error
            .as_ref()
            .and_then(|error| error.get("log_id"))
            .and_then(Value::as_str);
        return Err(platform_error(
            envelope.code,
            response_id(response).or(body_log_id),
            format!(
                "{resource} request rejected (HTTP {})",
                response.status_code
            ),
        ));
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

fn response_id(response: &ApiResp) -> Option<&str> {
    response.log_id().or_else(|| response.request_id())
}

pub(super) fn invalid_response(resource: &str, response: &ApiResp, reason: &str) -> LarkError {
    let status = response.status_code;
    let mut message = format!("{resource} response (HTTP {status}): {reason}");
    if let Some(id) = response_id(response) {
        message.push_str(&format!(" (request ID: {id})"));
    }
    LarkError::Http(aioduct::Error::Other(Box::new(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        message,
    ))))
}

pub(super) fn platform_error(code: i64, id: Option<&str>, message: String) -> LarkError {
    CodeError {
        code,
        msg: message,
        error: id.map(|id| CodeErrorInfo {
            log_id: Some(id.to_owned()),
            ..Default::default()
        }),
    }
    .into()
}
