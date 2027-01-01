use crate::id::MessageId;
use crate::service::im::{Destination, MessageReceipt};
use crate::{LarkClient, LarkError, RequestOption, SubmissionState};

use super::long_message::{Layout, MessagePart};

/// Evidence that one part was accepted. A manual reconciliation never
/// fabricates an HTTP response or a relationship that was not returned.
#[derive(Debug)]
#[non_exhaustive]
pub enum PartConfirmation {
    /// A checked response to an SDK send.
    Receipt(Box<MessageReceipt>),
    /// The application independently verified the message after a failure.
    Reconciled(MessageId),
}

impl PartConfirmation {
    /// Confirmed ID used when addressing a continuation to the first part.
    pub fn message_id(&self) -> &MessageId {
        match self {
            Self::Receipt(receipt) => receipt.message_id(),
            Self::Reconciled(id) => id,
        }
    }

    /// Original receipt when the sending operation returned one.
    pub fn receipt(&self) -> Option<&MessageReceipt> {
        match self {
            Self::Receipt(receipt) => Some(receipt),
            Self::Reconciled(_) => None,
        }
    }
}

/// An immutable delivery plan with mutable, ordered submission progress.
///
/// Retain this value after an error. Reusing it preserves the destination,
/// keys, format and part boundaries. The platform deduplicates within one
/// hour. The application owns durable storage, identity and reconciliation.
#[must_use]
pub struct Delivery {
    layout: Layout,
    parts: Vec<MessagePart>,
    confirmed: Vec<PartConfirmation>,
    stopped: Option<SubmissionState>,
    sender: Option<Sender>,
}

redacted_debug!(Delivery);

/// Bind a multi-step write to one app, explicit tenant and token kind.
/// The caller remains responsible for the owner of any rotated credential.
pub(super) struct Sender {
    app: String,
    tenant: Option<String>,
    as_user: bool,
}

impl Sender {
    pub(super) fn bind(
        slot: &mut Option<Self>,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        let app = client.config().app_id();
        let as_user = option.user_access_token.is_some();
        if let Some(sender) = slot {
            if sender.app != app || sender.tenant != option.tenant_key || sender.as_user != as_user
            {
                return Err(LarkError::conflict(
                    "sender",
                    "the app, tenant and token kind must stay the same",
                ));
            }
        } else {
            *slot = Some(Self {
                app: app.to_owned(),
                tenant: option.tenant_key.clone(),
                as_user,
            });
        }
        Ok(())
    }
}

impl Delivery {
    pub(super) fn new(layout: Layout, parts: Vec<MessagePart>) -> Self {
        Self {
            layout,
            parts,
            confirmed: Vec::new(),
            stopped: None,
            sender: None,
        }
    }

    /// All parts in order, including parts that have not been attempted.
    pub fn parts(&self) -> &[MessagePart] {
        &self.parts
    }

    /// The original recipient or reply target.
    pub fn destination(&self) -> &Destination {
        &self.layout.destination
    }

    /// Whether every continuation replies in a topic to the first message.
    pub fn starts_thread(&self) -> bool {
        self.layout.start_thread
    }

    /// All completed parts in order. These are never submitted again.
    pub fn confirmed(&self) -> &[PartConfirmation] {
        &self.confirmed
    }

    /// Index of the first unconfirmed part, or the part count when complete.
    pub fn next_index(&self) -> usize {
        self.confirmed.len()
    }

    /// The first pending part, including the part that caused a stop.
    pub fn next_part(&self) -> Option<&MessagePart> {
        self.parts.get(self.next_index())
    }

    /// Outcome of the most recent failed attempt. Dropping an in-flight send
    /// future conservatively leaves the part unconfirmed.
    pub fn stopped(&self) -> Option<SubmissionState> {
        self.stopped
    }

    /// Parts after a failed attempt that have never been submitted. Before
    /// the first attempt or after a successful step, includes the next part.
    pub fn unattempted(&self) -> &[MessagePart] {
        &self.parts[self.next_index() + usize::from(self.stopped.is_some())..]
    }

    /// Return true if the current part needs an explicit outcome before
    /// another send is permitted.
    pub fn needs_reconciliation(&self) -> bool {
        matches!(
            self.stopped,
            Some(SubmissionState::Unconfirmed | SubmissionState::InvalidReceipt)
        )
    }

    /// Record an independently verified message ID for the uncertain part.
    /// Pass the exact part key after checking the destination and content.
    pub fn confirm_sent(&mut self, key: &str, message: MessageId) -> Result<(), LarkError> {
        self.check_pending(key)?;
        self.confirmed.push(PartConfirmation::Reconciled(message));
        self.stopped = None;
        Ok(())
    }

    /// Permit resubmission of the same part and key after independently
    /// verifying that the platform did not accept the previous attempt.
    /// This call performs no I/O.
    pub fn confirm_not_sent(&mut self, key: &str) -> Result<(), LarkError> {
        self.check_pending(key)?;
        self.stopped = Some(SubmissionState::NotSubmitted);
        Ok(())
    }

    fn check_pending(&self, key: &str) -> Result<(), LarkError> {
        if !self.needs_reconciliation() || self.next_part().is_none_or(|part| part.key() != key) {
            return Err(LarkError::conflict(
                "part",
                "expected the current uncertain part's key",
            ));
        }
        Ok(())
    }

    /// Send the next part and retain its receipt, or return `None` when done.
    /// An explicit retry after rejection uses the same body, target and key.
    /// After an uncertain outcome this method refuses to write until the
    /// application calls [Self::confirm_sent] or [Self::confirm_not_sent].
    ///
    /// Use the same app, tenant and user throughout, including after token
    /// rotation. Token contents cannot establish the identity of their owner.
    pub async fn send_next(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<Option<&MessageReceipt>, LarkError> {
        if self.needs_reconciliation() {
            return Err(LarkError::conflict(
                "part",
                "reconcile the previous submission before proceeding",
            ));
        }
        let Some(part) = self.parts.get(self.confirmed.len()) else {
            return Ok(None);
        };
        let root = if self.layout.start_thread {
            self.confirmed.first().map(PartConfirmation::message_id)
        } else {
            None
        };
        let request =
            self.layout
                .request(part.text(), part.key(), self.confirmed.is_empty(), root)?;
        let mut im = client.im();
        if let Some(mode) = self.layout.mode {
            im = im.with_send_mode(mode);
        }
        Sender::bind(&mut self.sender, client, option)?;
        // Cancellation can race a successful platform write. Set the marker
        // before the first await and clear it only after recording a result.
        self.stopped = Some(SubmissionState::Unconfirmed);
        match im.message.send(&request, option).await {
            Ok(receipt) => {
                self.confirmed
                    .push(PartConfirmation::Receipt(Box::new(receipt)));
                self.stopped = None;
                Ok(self.confirmed.last().and_then(PartConfirmation::receipt))
            }
            Err(error) => {
                self.stopped = Some(error.submission_state());
                if self.confirmed.is_empty() && !self.needs_reconciliation() {
                    self.sender = None;
                }
                Err(error)
            }
        }
    }

    /// Send remaining parts in order and stop on the first error. Each part
    /// uses the IM transport's normal keyed retry budget. A failed attempt
    /// never triggers a change of target or format. Inspect [Self::confirmed],
    /// [Self::next_part] and [Self::stopped] before deciding how to proceed.
    pub async fn send_all(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        while self.send_next(client, option).await?.is_some() {}
        Ok(())
    }
}
