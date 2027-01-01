use crate::error::LarkError;
use crate::resp::ApiResp;
use crate::transport::SensitiveResource;

pub(super) fn required_segment<'a>(
    name: &'static str,
    value: &'a str,
) -> Result<&'a str, LarkError> {
    let value = value.trim();
    if matches!(value, "" | "." | "..") {
        return Err(LarkError::invalid(
            name,
            format!("{name} must be a nonempty ID"),
        ));
    }
    Ok(value)
}

pub(super) fn decode_response<T: serde::de::DeserializeOwned>(
    resource: SensitiveResource,
    response: &ApiResp,
) -> Result<Option<T>, LarkError> {
    response.decode_json_for(Some(resource)).map(|raw| raw.data)
}
