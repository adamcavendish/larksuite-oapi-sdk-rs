use std::time::Duration;

use tokio::time::Instant;

use crate::id::MessageId;
use crate::service::im::{EditableContent, UpdateMessageResp};
use crate::{LarkClient, LarkError, RequestOption, SubmissionState};

use super::delivery::Sender;
use super::split::wire_bytes;

/// Coalesce text edits for a single existing IM message. There is no
/// background task. Call [Self::flush] periodically and [Self::finish]
/// when the text is complete. CardKit uses a separate update protocol.
pub struct StreamUpdate {
    message_id: MessageId,
    content: String,
    remaining: Option<usize>,
    sender: Option<Sender>,
    throttle: Duration,
    last_flush: Option<Instant>,
    flushed_bytes: usize,
    finished: bool,
}

redacted_debug!(StreamUpdate);

impl StreamUpdate {
    /// Start with an empty text buffer. The first nonempty edit is due
    /// immediately. A zero duration allows each new edit to flush.
    pub fn new(message_id: MessageId, throttle: Duration) -> Self {
        Self {
            message_id,
            content: String::new(),
            remaining: None,
            sender: None,
            throttle,
            last_flush: None,
            flushed_bytes: 0,
            finished: false,
        }
    }

    /// The only message this operation can edit.
    pub fn message_id(&self) -> &MessageId {
        &self.message_id
    }

    /// Complete accumulated text, including any unflushed suffix.
    pub fn content(&self) -> &str {
        &self.content
    }

    /// Append a fragment. This does not trigger a network request.
    /// A fragment that would exceed the complete encoded edit limit leaves
    /// the previous buffer intact and available to flush.
    pub fn push(&mut self, text: &str) -> Result<(), LarkError> {
        if self.finished {
            return Err(LarkError::conflict("stream", "the text edit is finished"));
        }
        let remaining = match self.remaining {
            Some(bytes) => bytes,
            None => EditableContent::text_edit_budget()?,
        };
        if text.len() > remaining {
            return Err(edit_too_large());
        }
        let remaining = remaining
            .checked_sub(wire_bytes(text))
            .ok_or_else(edit_too_large)?;
        self.content.push_str(text);
        self.remaining = Some(remaining);
        Ok(())
    }

    /// Whether any new text remains to be confirmed.
    pub fn pending(&self) -> bool {
        self.content.len() != self.flushed_bytes
    }

    /// Whether the final flush completed successfully.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Send a single PUT if the content changed and the throttle elapsed.
    /// Failure preserves both the buffer and the previous successful flush
    /// time. Check the submission outcome before explicitly trying again.
    /// Keep the same app, tenant and token identity throughout the edit.
    pub async fn flush(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<Option<UpdateMessageResp>, LarkError> {
        if self
            .last_flush
            .is_some_and(|last| last.elapsed() < self.throttle)
        {
            return Ok(None);
        }
        self.write_pending(client, option).await
    }

    /// Bypass the throttle once for pending content, then reject later pushes.
    /// Calling finish again after success performs no I/O.
    pub async fn finish(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<Option<UpdateMessageResp>, LarkError> {
        let result = self.write_pending(client, option).await?;
        self.finished = true;
        Ok(result)
    }

    async fn write_pending(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<Option<UpdateMessageResp>, LarkError> {
        if !self.pending() {
            return Ok(None);
        }
        let content = EditableContent::Text(self.content.clone());
        let first = self.sender.is_none();
        Sender::bind(&mut self.sender, client, option)?;
        let response = match client
            .im()
            .message
            .update(&self.message_id, &content, option)
            .await
        {
            Ok(response) => response,
            Err(error) => {
                if first
                    && matches!(
                        error.submission_state(),
                        SubmissionState::NotSubmitted | SubmissionState::Rejected
                    )
                {
                    self.sender = None;
                }
                return Err(error);
            }
        };
        self.flushed_bytes = self.content.len();
        self.last_flush = Some(Instant::now());
        Ok(Some(response))
    }
}

fn edit_too_large() -> LarkError {
    LarkError::out_of_range("content", "encoded text edit exceeds the request limit")
}
