//! Filters shared by Minutes, Task and VC meeting searches.

use serde::Serialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::common::PageQuery;
use crate::error::LarkError;

#[derive(Clone, Copy, Default, Serialize)]
pub(super) struct TimeRange<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) start_time: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) end_time: Option<&'a str>,
}

impl TimeRange<'_> {
    pub(super) fn validate(&self, field: &'static str) -> Result<(), LarkError> {
        self.validate_order(field, true)
    }

    pub(super) fn validate_strict(&self, field: &'static str) -> Result<(), LarkError> {
        self.validate_order(field, false)
    }

    fn validate_order(&self, field: &'static str, allow_equal: bool) -> Result<(), LarkError> {
        let parse = |value: &str| {
            OffsetDateTime::parse(value, &Rfc3339).map_err(|_| {
                LarkError::invalid(field, format!("expected an RFC 3339 {field} with offset"))
            })
        };
        let start = self.start_time.map(parse).transpose()?;
        let end = self.end_time.map(parse).transpose()?;
        if let (Some(start), Some(end)) = (start, end)
            && (start > end || (!allow_equal && start == end))
        {
            let reason = if allow_equal {
                "start_time must not follow end_time"
            } else {
                "start_time must precede end_time"
            };
            return Err(LarkError::conflict(field, reason));
        }
        Ok(())
    }
}

pub(super) fn validate_keyword(query: Option<&str>) -> Result<(), LarkError> {
    if query.is_some_and(|s| s.trim().is_empty() || s.chars().count() > 50) {
        return Err(LarkError::invalid(
            "query",
            "expected a nonblank query of up to 50 characters",
        ));
    }
    Ok(())
}

pub(super) fn validate_page(page: PageQuery<'_>) -> Result<(), LarkError> {
    if page.page_size.is_some_and(|n| !(1..=30).contains(&n)) {
        return Err(LarkError::out_of_range(
            "page_size",
            "page_size must be 1–30",
        ));
    }
    if page.page_token.is_some_and(str::is_empty) {
        return Err(LarkError::missing("page_token", "empty page_token"));
    }
    Ok(())
}

pub(super) fn validate_open_ids(ids: &[&str]) -> Result<(), LarkError> {
    if ids.is_empty()
        || ids
            .iter()
            .any(|id| !id.starts_with("ou_") || id.len() == 3 || id.contains(char::is_whitespace))
    {
        return Err(LarkError::missing(
            "open_ids",
            "expected a nonempty list of open IDs",
        ));
    }
    Ok(())
}
