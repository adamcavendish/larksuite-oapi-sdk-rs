use crate::error::LarkError;
use crate::service::common::validate_path_id;

pub mod v1;
pub mod v2;

pub use v1::*;

// Permission requests and secure label updates accept different resource types.
fn validate_bare_token(file_token: &str) -> Result<(), LarkError> {
    validate_path_id("file_token", file_token)?;
    if file_token.chars().any(|c| {
        c.is_control()
            || c.is_whitespace()
            || matches!(c, '/' | '\\' | '?' | '#' | '%' | '\u{200b}'..='\u{200d}' |
                    '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    }) {
        return Err(LarkError::IllegalParam("expected a bare file token".into()));
    }
    Ok(())
}
