//! An explicit snapshot buffer. There are no background tasks or automatic writes.

use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};
use tokio::time::Instant;

use super::{
    CardDelivery, CardKitUpdateSession, CardSettings, IdempotencyKey, PendingUpdate,
    UpdateConfirmation, v2,
};
use crate::id::ElementId;
use crate::service::cardkit::validate_length;
use crate::{LarkClient, LarkError, RequestOption};

/// Progress of a single streamed text element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StreamStatus {
    /// The buffer can accept a new snapshot when there is no pending write.
    Open,
    /// The last snapshot is frozen until its update succeeds.
    FinalContent,
    /// The last snapshot is confirmed. Only the streaming-mode change remains.
    Closing,
    /// Streaming mode was turned off successfully.
    Finished,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    content: String,
    key: IdempotencyKey,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case", deny_unknown_fields)]
enum Phase {
    Open { buffered: Option<Snapshot> },
    FinalContent { close_key: IdempotencyKey },
    Closing {},
    Finished { close_key: IdempotencyKey },
}

fn stop_settings() -> CardSettings {
    CardSettings::new().config(v2::Config::new().streaming_mode(false))
}

fn invalid_stream() -> LarkError {
    LarkError::conflict(
        "stream",
        "operation is inconsistent with the current stream state",
    )
}

fn reserve_shutdown(session: &CardKitUpdateSession) -> Result<(), LarkError> {
    if session.next_sequence().and_then(|n| n.next()).is_none() {
        return Err(LarkError::out_of_range(
            "sequence",
            "reserve the final sequence for disabling streaming mode",
        ));
    }
    Ok(())
}

/// One delivered entity and the complete text of its most recent unsent
/// snapshot. The application schedules flushes and persists this whole state.
/// A final flush bypasses the minimum interval, then disables streaming mode.
#[derive(Serialize)]
pub struct CardContentStream {
    delivery: CardDelivery,
    element_id: ElementId,
    min_interval: Duration,
    phase: Phase,
    #[serde(skip)]
    last_flush: Option<Instant>,
}

redacted_debug!(CardContentStream);

impl<'de> Deserialize<'de> for CardContentStream {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Saved {
            delivery: CardDelivery,
            element_id: ElementId,
            min_interval: Duration,
            phase: Phase,
        }
        let saved = Saved::deserialize(deserializer)?;
        let stream = Self {
            delivery: saved.delivery,
            element_id: saved.element_id,
            min_interval: saved.min_interval,
            phase: saved.phase,
            // Never persist a process-local monotonic clock.
            last_flush: Some(Instant::now()),
        };
        stream
            .validate_checkpoint()
            .map_err(serde::de::Error::custom)?;
        Ok(stream)
    }
}

impl CardContentStream {
    /// Start buffering snapshots for one element of a delivered entity.
    /// The card must already be in streaming mode. Enforce any application
    /// or platform rate limits across separate writers outside this buffer.
    pub fn new(
        delivery: CardDelivery,
        element_id: ElementId,
        min_interval: Duration,
    ) -> Result<Self, LarkError> {
        let stream = Self {
            delivery,
            element_id,
            min_interval,
            phase: Phase::Open { buffered: None },
            last_flush: None,
        };
        let session = stream.updates()?;
        if session.pending().is_some() || session.next_sequence().is_none() {
            return Err(invalid_stream());
        }
        Ok(stream)
    }

    fn updates(&self) -> Result<&CardKitUpdateSession, LarkError> {
        self.delivery.updates().ok_or_else(invalid_stream)
    }

    fn validate_checkpoint(&self) -> Result<(), LarkError> {
        let session = self.updates()?;
        let content = |id: &ElementId| {
            if id == &self.element_id {
                Ok(())
            } else {
                Err(invalid_stream())
            }
        };
        match (&self.phase, session.pending()) {
            (Phase::Open { buffered }, None) if session.next_sequence().is_some() => {
                if let Some(snapshot) = buffered {
                    self.check_snapshot(&snapshot.content, &snapshot.key)?;
                }
                Ok(())
            }
            (Phase::Open { buffered: None }, Some(PendingUpdate::Content { element_id, .. })) => {
                reserve_shutdown(session)?;
                content(element_id)
            }
            (
                Phase::FinalContent { close_key },
                Some(PendingUpdate::Content { element_id, body }),
            ) => {
                reserve_shutdown(session)?;
                if body.uuid.as_ref() == Some(close_key)
                    || session
                        .last_confirmation()
                        .is_some_and(|last| &last.metadata.idempotency_key == close_key)
                {
                    return Err(invalid_stream());
                }
                content(element_id)
            }
            (Phase::Closing {}, Some(PendingUpdate::Settings { body })) => {
                if body.settings.as_deref() != Some(stop_settings().encoded_data()?.as_str()) {
                    return Err(invalid_stream());
                }
                Ok(())
            }
            (Phase::Finished { close_key }, None)
                if session
                    .last_confirmation()
                    .is_some_and(|last| &last.metadata.idempotency_key == close_key) =>
            {
                Ok(())
            }
            _ => Err(invalid_stream()),
        }
    }

    /// The immutable delivery and its current sequence or locked request.
    pub fn delivery(&self) -> &CardDelivery {
        &self.delivery
    }

    /// Leave the buffer to perform explicit entity operations, such as a
    /// full-document fallback. Any pending request remains locked. This
    /// discards unsent snapshots and does not send an implicit final update.
    pub fn into_delivery(self) -> CardDelivery {
        self.delivery
    }

    /// Whether more snapshots are accepted or shutdown has started.
    pub fn status(&self) -> StreamStatus {
        match self.phase {
            Phase::Open { .. } => StreamStatus::Open,
            Phase::FinalContent { .. } => StreamStatus::FinalContent,
            Phase::Closing {} => StreamStatus::Closing,
            Phase::Finished { .. } => StreamStatus::Finished,
        }
    }

    fn check_snapshot(&self, content: &str, key: &IdempotencyKey) -> Result<(), LarkError> {
        validate_length("content", content, 100_000)?;
        let session = self.updates()?;
        if session.pending().is_some() {
            return Err(invalid_stream());
        }
        reserve_shutdown(session)?;
        if session
            .last_confirmation()
            .is_some_and(|last| &last.metadata.idempotency_key == key)
        {
            return Err(LarkError::conflict(
                "uuid",
                "use a new key for a new snapshot",
            ));
        }
        Ok(())
    }

    /// Retain only the latest unsent full text and key. Never replace a
    /// pending operation or reopen a stream once shutdown has begun. The
    /// last available sequence is reserved for disabling streaming mode.
    pub fn push(
        &mut self,
        content: impl Into<String>,
        key: IdempotencyKey,
    ) -> Result<(), LarkError> {
        let content = content.into();
        self.check_snapshot(&content, &key)?;
        let Phase::Open { buffered } = &mut self.phase else {
            return Err(invalid_stream());
        };
        *buffered = Some(Snapshot { content, key });
        Ok(())
    }

    /// True when an unsent snapshot is due. A restarted process waits one
    /// fresh interval. Explicit flush and finish bypass this timer.
    pub fn is_due(&self) -> bool {
        matches!(self.phase, Phase::Open { buffered: Some(_) })
            && self
                .last_flush
                .is_none_or(|time| time.elapsed() >= self.min_interval)
    }

    /// Freeze a buffered snapshot for persistence before I/O. Returns false
    /// for an empty buffer. The exact request is visible via delivery().
    pub fn prepare_flush(&mut self) -> Result<bool, LarkError> {
        let Phase::Open { buffered } = &mut self.phase else {
            return Err(invalid_stream());
        };
        let Some(snapshot) = buffered else {
            return Ok(false);
        };
        let session = self.delivery.updates_mut()?;
        reserve_shutdown(session)?;
        session.prepare_content(&self.element_id, &snapshot.content, snapshot.key.clone())?;
        *buffered = None;
        Ok(true)
    }

    /// Force a buffered or freshly prepared snapshot through immediately.
    /// Returns false if no update is needed. An unconfirmed submission
    /// requires an explicit retry or independent reconciliation.
    pub async fn flush(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<bool, LarkError> {
        self.prepare_flush()?;
        if self.updates()?.pending().is_none() {
            return Ok(false);
        }
        self.submit_one(client, option).await?;
        Ok(true)
    }

    /// Freeze the final text and reserve a separate UUID for disabling
    /// streaming. Persist the resulting state before calling finish().
    pub fn prepare_finish(&mut self, close_key: IdempotencyKey) -> Result<(), LarkError> {
        let Phase::Open { buffered } = &self.phase else {
            return Err(invalid_stream());
        };
        let session = self.updates()?;
        if session.pending().is_some() {
            return Err(invalid_stream());
        }
        if let Some(snapshot) = buffered {
            if snapshot.key == close_key
                || session
                    .last_confirmation()
                    .is_some_and(|last| last.metadata.idempotency_key == close_key)
            {
                return Err(LarkError::conflict(
                    "uuid",
                    "use a distinct UUID to close streaming",
                ));
            }
            self.prepare_flush()?;
            self.phase = Phase::FinalContent { close_key };
        } else {
            self.delivery
                .updates_mut()?
                .prepare_settings(&stop_settings(), close_key)?;
            self.phase = Phase::Closing {};
        }
        Ok(())
    }

    /// Flush the final snapshot and disable streaming in order. Re-entering
    /// a finished stream returns the original confirmation with no new I/O.
    pub async fn finish(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<&UpdateConfirmation, LarkError> {
        if self.finish_step(client, option).await? == StreamStatus::Closing {
            self.finish_step(client, option).await?;
        }
        self.updates()?
            .last_confirmation()
            .ok_or_else(invalid_stream)
    }

    /// Submit at most one final write. Persist the returned state before
    /// calling again if the application needs a checkpoint between final
    /// text and the settings change.
    pub async fn finish_step(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<StreamStatus, LarkError> {
        match self.phase {
            Phase::Open { .. } => return Err(invalid_stream()),
            Phase::FinalContent { .. } | Phase::Closing {} => {
                self.submit_one(client, option).await?
            }
            Phase::Finished { .. } => {}
        }
        Ok(self.status())
    }

    /// Explicitly repeat one unconfirmed request with its original payload
    /// and key. On successful final text, finish() sends the remaining settings.
    pub async fn retry_pending(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        self.delivery.updates_mut()?.retry(client, option).await?;
        self.after_confirmation()
    }

    /// Continue after the application independently confirmed the pending
    /// request. No additional request is made by this method.
    pub fn confirm_applied(&mut self) -> Result<(), LarkError> {
        self.delivery.updates_mut()?.confirm_applied()?;
        self.after_confirmation()
    }

    async fn submit_one(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        self.delivery
            .updates_mut()?
            .submit_prepared(client, option)
            .await?;
        self.after_confirmation()
    }

    fn after_confirmation(&mut self) -> Result<(), LarkError> {
        self.last_flush = Some(Instant::now());
        let session = self.delivery.updates_mut()?;
        match &self.phase {
            Phase::Open { .. } => {}
            Phase::FinalContent { close_key } => {
                session.prepare_settings(&stop_settings(), close_key.clone())?;
                self.phase = Phase::Closing {};
            }
            Phase::Closing {} => {
                let last = session.last_confirmation().ok_or_else(invalid_stream)?;
                self.phase = Phase::Finished {
                    close_key: last.metadata.idempotency_key.clone(),
                };
            }
            Phase::Finished { .. } => return Err(invalid_stream()),
        }
        Ok(())
    }
}
