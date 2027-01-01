use crate::error::LarkError;
use crate::service::common::{is_unsafe_token_char, validate_path_id};

pub mod v1;
pub mod v2;

pub use v1::*;

// Permission requests and secure label updates accept different resource types.
fn validate_bare_token(file_token: &str) -> Result<(), LarkError> {
    validate_path_id("file_token", file_token)?;
    if file_token.chars().any(is_unsafe_token_char) {
        return Err(LarkError::invalid(
            "file_token",
            "expected a bare file token",
        ));
    }
    Ok(())
}
