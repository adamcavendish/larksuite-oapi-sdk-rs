//! A create operation and its single IM submission are separate durability
//! boundaries. The application supplies the IM UUID and owns the checkpoints.

use std::time::SystemTime;

use serde::{Deserialize, Deserializer, Serialize};

use super::session::{EntityOwner, check_lifetime};
use super::{CardDocument, CardEntityMessage, CardKitUpdateSession, v2};
use crate::card::PatchableCard;
use crate::id::{CardId, ChatId, MessageId, ThreadId};
use crate::service::common::EmptyResp;
use crate::service::im::{
    Destination, Message, MessageReceipt, MessageType, OutboundContent, Recipient, SendMessage,
};
use crate::{LarkClient, LarkError, RequestOption, ResponseFieldFailure, SubmissionState};

/// Confirmation retained in a delivery checkpoint. For the full private IM
/// response, keep the MessageReceipt returned by submit separately.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardMessageReceipt {
    message_id: MessageId,
    /// Chat reported in the response.
    pub chat_id: Option<ChatId>,
    /// Root reported by IM.
    pub root_id: Option<MessageId>,
    /// Parent reported by IM.
    pub parent_id: Option<MessageId>,
    /// Topic reported by IM.
    pub thread_id: Option<ThreadId>,
    /// HTTP status for a direct submission. Absent after a history lookup.
    pub status: Option<u16>,
    /// Platform log ID.
    pub log_id: Option<String>,
    /// HTTP request ID.
    pub request_id: Option<String>,
}

redacted_debug!(CardMessageReceipt);

impl CardMessageReceipt {
    /// The confirmed IM message, distinct from any entity ID.
    pub fn message_id(&self) -> &MessageId {
        &self.message_id
    }
}

impl TryFrom<&MessageReceipt> for CardMessageReceipt {
    type Error = LarkError;

    fn try_from(receipt: &MessageReceipt) -> Result<Self, LarkError> {
        if receipt.data().deleted == Some(true) {
            return Err(receipt
                .api_resp()
                .invalid_field("data.deleted", ResponseFieldFailure::Conflict));
        }
        if receipt.upper_message_id().is_some() {
            return Err(receipt
                .api_resp()
                .invalid_field("data.upper_message_id", ResponseFieldFailure::Conflict));
        }
        if receipt
            .data()
            .msg_type
            .as_deref()
            .is_some_and(|kind| kind != MessageType::INTERACTIVE)
        {
            return Err(receipt
                .api_resp()
                .invalid_field("data.msg_type", ResponseFieldFailure::Conflict));
        }
        Ok(Self {
            message_id: receipt.message_id().clone(),
            chat_id: receipt.chat_id().cloned(),
            root_id: receipt.root_id().cloned(),
            parent_id: receipt.parent_id().cloned(),
            thread_id: receipt.thread_id().cloned(),
            status: Some(receipt.api_resp().status_code),
            log_id: receipt.api_resp().log_id().map(str::to_owned),
            request_id: receipt.api_resp().request_id().map(str::to_owned),
        })
    }
}

/// A single IM submission can either display the entity or a shared document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DeliveryStatus {
    /// The entity exists and has not been submitted for display.
    Created,
    /// The application can persist this state and call submit.
    Prepared,
    /// The previous submission may have taken effect. Reconcile before continuing.
    Unconfirmed,
    /// The write was rejected or confirmed not to have been submitted.
    NotDelivered,
    /// An ordinary shared card can now be updated with IM PATCH.
    Ordinary,
    /// A displayed entity can now be updated through CardKit.
    Delivered,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Display {
    Entity {
        card_id: CardId,
        created_at: SystemTime,
    },
    Shared {
        #[serde(deserialize_with = "checked_document")]
        document: v2::CardDocument,
    },
}

fn checked_document<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<v2::CardDocument, D::Error> {
    v2::CardDocument::new(v2::Card::deserialize(deserializer)?)
        .map_err(|_| serde::de::Error::custom("invalid shared document"))
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Submission {
    Created,
    Pending,
    NotDelivered,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeliveryRequest {
    owner: EntityOwner,
    display: Display,
    destination: Destination,
    uuid: String,
    submission: Submission,
    #[serde(skip)]
    prepared: bool,
}

impl DeliveryRequest {
    fn message(&self) -> Result<SendMessage, LarkError> {
        let content = match &self.display {
            Display::Entity { card_id, .. } => {
                OutboundContent::card(&CardEntityMessage::new(card_id.clone()))?
            }
            Display::Shared { document } => OutboundContent::card(document)?,
        };
        let message = SendMessage::new(self.destination.clone(), content).uuid(&self.uuid);
        Ok(match &self.destination {
            Destination::Create(Recipient::Chat(chat)) => message.expect_chat(chat),
            _ => message,
        })
    }

    fn checked_time(&self) -> Result<(), LarkError> {
        if let Display::Entity { created_at, .. } = &self.display {
            check_lifetime(*created_at)?;
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "stage", rename_all = "snake_case", deny_unknown_fields)]
enum Stage {
    Awaiting {
        request: DeliveryRequest,
    },
    Ordinary {
        receipt: CardMessageReceipt,
        owner: Option<EntityOwner>,
    },
    Delivered {
        receipt: CardMessageReceipt,
        updates: Box<CardKitUpdateSession>,
    },
}

/// One card delivery. Persist the prepared state before each IM submission.
/// A restored prepared submission always requires reconciliation. No other
/// task can submit through the same handle while a write is in progress.
///
/// A checkpoint contains private content and destination IDs. Protect it
/// against disclosure and modification and coordinate a single external writer.
#[derive(Serialize)]
#[serde(transparent)]
pub struct CardDelivery(Stage);

redacted_debug!(CardDelivery);

impl<'de> Deserialize<'de> for CardDelivery {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let stage = Stage::deserialize(deserializer)?;
        match &stage {
            Stage::Awaiting { request } => {
                validate_target(&request.destination, &request.uuid)
                    .map_err(serde::de::Error::custom)?;
                if matches!(request.display, Display::Shared { .. })
                    && matches!(request.submission, Submission::Created)
                {
                    return Err(serde::de::Error::custom(
                        "a shared card has no creation step",
                    ));
                }
            }
            Stage::Delivered { updates, .. } if updates.created_at().is_none() => {
                return Err(serde::de::Error::missing_field("created_at"));
            }
            Stage::Delivered { updates, .. } if updates.owner.is_none() => {
                return Err(serde::de::Error::missing_field("owner"));
            }
            Stage::Delivered { receipt, .. } | Stage::Ordinary { receipt, .. } => {
                if receipt
                    .status
                    .is_some_and(|status| !(200..300).contains(&status))
                {
                    return Err(serde::de::Error::custom("invalid IM confirmation status"));
                }
            }
        }
        Ok(Self(stage))
    }
}

fn validate_target(destination: &Destination, uuid: &str) -> Result<(), LarkError> {
    if let Destination::Create(recipient) = destination {
        recipient.validate()?;
    }
    crate::transport::validate_message_key(Some(uuid))
}

impl CardDelivery {
    /// Create one entity without sending a message. Save the returned state
    /// immediately. Creation has no idempotency key and cannot be retried
    /// safely after an ambiguous failure.
    pub async fn create(
        client: &LarkClient,
        document: &v2::CardDocument,
        destination: Destination,
        uuid: impl Into<String>,
        option: &RequestOption,
    ) -> Result<Self, LarkError> {
        let uuid = uuid.into();
        validate_target(&destination, &uuid)?;
        let owner = EntityOwner::from_client(client, option)?;
        let created_at = SystemTime::now();
        let response = client
            .cardkit_cards()
            .create(&CardDocument::from(document), option)
            .await?;
        Ok(Self(Stage::Awaiting {
            request: DeliveryRequest {
                owner,
                display: Display::Entity {
                    card_id: response.card_id()?.clone(),
                    created_at,
                },
                destination,
                uuid,
                submission: Submission::Created,
                prepared: false,
            },
        }))
    }

    /// Retain the IM receipt for a shared card sent outside this flow.
    /// The caller verifies the shared card and sending identity. No CardKit
    /// entity or artificial sequence is attached.
    pub fn ordinary(receipt: &MessageReceipt) -> Result<Self, LarkError> {
        Ok(Self(Stage::Ordinary {
            receipt: receipt.try_into()?,
            owner: None,
        }))
    }

    /// Identify which operation the application can perform next.
    pub fn status(&self) -> DeliveryStatus {
        match &self.0 {
            Stage::Ordinary { .. } => DeliveryStatus::Ordinary,
            Stage::Delivered { .. } => DeliveryStatus::Delivered,
            Stage::Awaiting { request } => match request.submission {
                Submission::Created => DeliveryStatus::Created,
                Submission::Pending if request.prepared => DeliveryStatus::Prepared,
                Submission::Pending => DeliveryStatus::Unconfirmed,
                Submission::NotDelivered => DeliveryStatus::NotDelivered,
            },
        }
    }

    /// Original IM target and deduplication key until delivery is confirmed.
    pub fn target(&self) -> Option<(&Destination, &str)> {
        match &self.0 {
            Stage::Awaiting { request } => Some((&request.destination, &request.uuid)),
            _ => None,
        }
    }

    /// The created entity, if this flow has one.
    pub fn card_id(&self) -> Option<&CardId> {
        match &self.0 {
            Stage::Awaiting { request } => match &request.display {
                Display::Entity { card_id, .. } => Some(card_id),
                Display::Shared { .. } => None,
            },
            Stage::Delivered { updates, .. } => Some(updates.card_id()),
            Stage::Ordinary { .. } => None,
        }
    }

    /// Local time recorded just before entity creation. The server enforces
    /// the actual expiration time.
    pub fn created_at(&self) -> Option<SystemTime> {
        match &self.0 {
            Stage::Awaiting { request } => match &request.display {
                Display::Entity { created_at, .. } => Some(*created_at),
                Display::Shared { .. } => None,
            },
            Stage::Delivered { updates, .. } => updates.created_at(),
            Stage::Ordinary { .. } => None,
        }
    }

    /// Confirmed IM information, including the message ID.
    pub fn receipt(&self) -> Option<&CardMessageReceipt> {
        match &self.0 {
            Stage::Ordinary { receipt, .. } | Stage::Delivered { receipt, .. } => Some(receipt),
            _ => None,
        }
    }

    /// Inspect the entity update state without borrowing an HTTP client.
    pub fn updates(&self) -> Option<&CardKitUpdateSession> {
        match &self.0 {
            Stage::Delivered { updates, .. } => Some(updates),
            _ => None,
        }
    }

    /// Obtain exclusive access to mutations after entity delivery.
    pub fn updates_mut(&mut self) -> Result<&mut CardKitUpdateSession, LarkError> {
        match &mut self.0 {
            Stage::Delivered { updates, .. } => Ok(updates),
            _ => Err(LarkError::conflict(
                "delivery",
                "the entity has no confirmed IM receipt",
            )),
        }
    }

    fn awaiting(&mut self) -> Result<&mut DeliveryRequest, LarkError> {
        match &mut self.0 {
            Stage::Awaiting { request } => Ok(request),
            _ => Err(LarkError::conflict(
                "delivery",
                "this card was already delivered",
            )),
        }
    }

    /// Reserve an IM submission for this target and key. Persist the updated
    /// delivery before calling submit. A crash after that point is ambiguous.
    pub fn prepare_delivery(&mut self) -> Result<(), LarkError> {
        let request = self.awaiting()?;
        if matches!(request.submission, Submission::Pending) {
            return Err(LarkError::conflict(
                "delivery",
                "resolve the original IM submission first",
            ));
        }
        if let Err(error) = request.checked_time() {
            request.submission = Submission::NotDelivered;
            return Err(error);
        }
        request.submission = Submission::Pending;
        request.prepared = true;
        Ok(())
    }

    /// Switch permanently to a shared 2.0 document at the same destination.
    /// Only use this if the rejection reason allows fallback. The application
    /// supplies a different key for the new content. Persist before submitting.
    pub fn prepare_ordinary(
        &mut self,
        document: &v2::CardDocument,
        uuid: impl Into<String>,
    ) -> Result<(), LarkError> {
        let request = self.awaiting()?;
        if !matches!(request.submission, Submission::NotDelivered)
            || !matches!(request.display, Display::Entity { .. })
        {
            return Err(LarkError::conflict(
                "delivery",
                "ordinary fallback requires confirmed entity non-delivery",
            ));
        }
        let uuid = uuid.into();
        validate_target(&request.destination, &uuid)?;
        if uuid == request.uuid {
            return Err(LarkError::conflict(
                "uuid",
                "changed content requires a different IM key",
            ));
        }
        SendMessage::new(
            request.destination.clone(),
            OutboundContent::card(document)?,
        )
        .uuid(&uuid)
        .validate_size(None)?;
        request.display = Display::Shared {
            document: document.clone(),
        };
        request.uuid = uuid;
        request.submission = Submission::Pending;
        request.prepared = true;
        Ok(())
    }

    /// Send the prepared message. No implicit fallback or repeated submission
    /// is allowed after cancellation, a missing ID or an unknown outcome.
    pub async fn submit(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<MessageReceipt, LarkError> {
        let request = self.awaiting()?;
        if !request.prepared {
            return Err(LarkError::conflict(
                "delivery",
                "prepare the delivery or reconcile its outcome",
            ));
        }
        request.owner.check(client, option)?;
        request.prepared = false;
        let message = match request.checked_time().and_then(|()| request.message()) {
            Ok(message) => message,
            Err(error) => {
                request.submission = Submission::NotDelivered;
                return Err(error);
            }
        };
        match client.im().message.send(&message, option).await {
            Ok(receipt) => {
                self.confirm_delivered(&receipt)?;
                Ok(receipt)
            }
            Err(error) => {
                if matches!(
                    error.submission_state(),
                    SubmissionState::NotSubmitted | SubmissionState::Rejected
                ) {
                    request.submission = Submission::NotDelivered;
                }
                Err(error)
            }
        }
    }

    /// Resolve an ambiguous IM submission using a receipt independently
    /// verified to belong to this exact delivery.
    pub fn confirm_delivered(&mut self, receipt: &MessageReceipt) -> Result<(), LarkError> {
        self.record_delivery(receipt.try_into()?)
    }

    /// Resolve an uncertain write after the application locates and verifies
    /// the corresponding card in IM history. The application must check the
    /// sender, tenant, destination and exact card before using this method.
    pub fn confirm_from_history(&mut self, message: &Message) -> Result<(), LarkError> {
        if message.msg_type.as_str() != Some(MessageType::INTERACTIVE) {
            return Err(LarkError::invalid_parameter("msg_type"));
        }
        if message.deleted == Some(true) {
            return Err(LarkError::invalid_parameter("deleted"));
        }
        let ids = message.identifiers()?;
        if ids.upper_message_id().is_some() {
            return Err(LarkError::invalid_parameter("upper_message_id"));
        }
        self.record_delivery(CardMessageReceipt {
            message_id: ids.message_id().clone(),
            chat_id: ids.chat_id().cloned(),
            root_id: ids.root_id().cloned(),
            parent_id: ids.parent_id().cloned(),
            thread_id: ids.thread_id().cloned(),
            status: None,
            log_id: None,
            request_id: None,
        })
    }

    fn record_delivery(&mut self, receipt: CardMessageReceipt) -> Result<(), LarkError> {
        if self.status() != DeliveryStatus::Unconfirmed {
            return Err(LarkError::conflict(
                "delivery",
                "no unconfirmed IM submission",
            ));
        }
        let request = self.awaiting()?;
        if let Destination::Create(Recipient::Chat(chat)) = &request.destination
            && receipt.chat_id.as_ref() != Some(chat)
        {
            return Err(LarkError::conflict(
                "chat_id",
                "receipt must identify the target chat",
            ));
        }
        self.0 = match &request.display {
            Display::Entity {
                card_id,
                created_at,
            } => {
                let mut updates =
                    CardKitUpdateSession::new(card_id.clone()).with_creation_time(*created_at);
                updates.owner = Some(request.owner.clone());
                Stage::Delivered {
                    receipt,
                    updates: Box::new(updates),
                }
            }
            Display::Shared { .. } => Stage::Ordinary {
                receipt,
                owner: Some(request.owner.clone()),
            },
        };
        Ok(())
    }

    /// Call only after independently confirming that no message was sent.
    pub fn confirm_not_delivered(&mut self) -> Result<(), LarkError> {
        if self.status() != DeliveryStatus::Unconfirmed {
            return Err(LarkError::conflict(
                "delivery",
                "no unconfirmed IM submission",
            ));
        }
        self.awaiting()?.submission = Submission::NotDelivered;
        Ok(())
    }

    /// Patch a shared card using the confirmed message ID. An entity always
    /// requires CardKit updates, including a full-document fallback.
    pub async fn patch_ordinary(
        &self,
        client: &LarkClient,
        document: &impl PatchableCard,
        option: &RequestOption,
    ) -> Result<EmptyResp, LarkError> {
        let Stage::Ordinary { receipt, owner } = &self.0 else {
            return Err(LarkError::conflict(
                "delivery",
                "IM PATCH requires a shared card",
            ));
        };
        if let Some(owner) = owner {
            owner.check(client, option)?;
        }
        client
            .im()
            .message
            .patch(receipt.message_id(), document, option)
            .await
    }
}
