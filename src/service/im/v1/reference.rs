//! Match a returned message before using any of its content.

use super::{GetMessageQuery, GetMessageResp, Message};
use crate::id::{ChatId, MessageId, ReceivedId, ThreadId};
use crate::{ApiResp, LarkError, ResponseFieldFailure};

/// An application-selected reference with optional, independently required
/// chat and thread evidence. A root ID never substitutes for a thread ID.
#[derive(Clone, Copy, Debug)]
#[must_use]
pub struct MessageReference<'a> {
    message_id: &'a MessageId,
    chat_id: Option<&'a ChatId>,
    thread_id: Option<&'a ThreadId>,
}

impl<'a> MessageReference<'a> {
    /// Choose an exact target, for example a trigger's parent or root.
    pub fn new(message_id: &'a MessageId) -> Self {
        Self {
            message_id,
            chat_id: None,
            thread_id: None,
        }
    }

    /// Require the selected message itself to belong to this chat.
    pub fn in_chat(mut self, chat_id: &'a ChatId) -> Self {
        self.chat_id = Some(chat_id);
        self
    }

    /// Require the selected message itself to belong to this thread.
    pub fn in_thread(mut self, thread_id: &'a ThreadId) -> Self {
        self.thread_id = Some(thread_id);
        self
    }

    /// Construct the read query. Scope checks apply locally to the response.
    pub fn query(self) -> GetMessageQuery<'a> {
        GetMessageQuery::new(self.message_id)
    }
}

fn require_scope<T: PartialEq>(
    response: &ApiResp,
    actual: &ReceivedId<T>,
    expected: Option<&T>,
    field: &'static str,
) -> Result<(), LarkError> {
    if let Some(expected) = expected
        && actual.response_field(response, field)? != expected
    {
        return Err(response.invalid_field(field, ResponseFieldFailure::Conflict));
    }
    Ok(())
}

impl GetMessageResp {
    pub(super) fn items(&self) -> Result<&[Message], LarkError> {
        self.data
            .as_ref()
            .ok_or_else(|| self.api_resp.missing_field("data"))?
            .items
            .as_deref()
            .ok_or_else(|| self.api_resp.missing_field("data.items"))
    }

    /// Borrow exactly one matching, undeleted, top-level message. Fails if
    /// any requested chat or thread evidence is absent, malformed or mismatched.
    /// This never fetches content. The original items remain available for
    /// explicit expansion. The caller is responsible for access policy.
    pub fn resolve(&self, reference: MessageReference<'_>) -> Result<&Message, LarkError> {
        let mut matches = self
            .items()?
            .iter()
            .filter(|item| item.message_id.valid() == Some(reference.message_id));
        let item = matches
            .next()
            .ok_or_else(|| self.api_resp.missing_field("data.items[].message_id"))?;
        if matches.next().is_some() {
            return Err(self
                .api_resp
                .invalid_field("data.items[].message_id", ResponseFieldFailure::Conflict));
        }
        match item.upper_message_id.optional() {
            Ok(None) => {}
            Ok(Some(_)) => {
                return Err(self.api_resp.invalid_field(
                    "data.items[].upper_message_id",
                    ResponseFieldFailure::Conflict,
                ));
            }
            Err(_) => {
                return Err(self.api_resp.invalid_field(
                    "data.items[].upper_message_id",
                    ResponseFieldFailure::Invalid,
                ));
            }
        }
        require_scope(
            &self.api_resp,
            &item.chat_id,
            reference.chat_id,
            "data.items[].chat_id",
        )?;
        require_scope(
            &self.api_resp,
            &item.thread_id,
            reference.thread_id,
            "data.items[].thread_id",
        )?;
        if item.deleted == Some(true) {
            return Err(self
                .api_resp
                .invalid_field("data.items[].deleted", ResponseFieldFailure::Conflict));
        }
        Ok(item)
    }
}
