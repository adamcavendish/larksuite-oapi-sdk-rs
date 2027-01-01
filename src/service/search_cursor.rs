use std::collections::HashSet;

use crate::error::LarkError;

// IM message and chat searches can return a continuation even on an empty page.
pub(super) fn continuation<'a>(
    has_more: Option<bool>,
    primary: Option<&'a str>,
    alternate: Option<&'a str>,
) -> Option<&'a str> {
    [primary, alternate]
        .into_iter()
        .flatten()
        .find(|token| has_more == Some(true) && !token.is_empty())
}

#[derive(Clone)]
pub(super) struct SearchCursor {
    seen: HashSet<String>,
    token: Option<String>,
    done: bool,
}

impl SearchCursor {
    pub(super) fn new(start: Option<&str>) -> Self {
        Self {
            seen: HashSet::new(),
            token: start.map(str::to_owned),
            done: false,
        }
    }

    pub(super) fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub(super) fn done(&self) -> bool {
        self.done
    }

    // Commit only a successful fetch. Invalid continuations terminate the walk.
    pub(super) fn advance(&mut self, has_more: bool, next: Option<&str>) -> Result<(), LarkError> {
        self.done = true;
        if let Some(token) = self.token.take() {
            self.seen.insert(token);
        }
        if has_more {
            let token = next.ok_or(LarkError::MissingPageToken)?;
            if self.seen.contains(token) {
                return Err(LarkError::RepeatedPageToken);
            }
            self.token = Some(token.to_owned());
            self.done = false;
        }
        Ok(())
    }
}
