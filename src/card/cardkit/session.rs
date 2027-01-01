//! One writer owns the exact next request, including its key and sequence.

use std::time::{Duration, SystemTime};

use serde::{Deserialize, Deserializer, Serialize};

use super::{
    CardBatchAction, CardDocument, CardElement, CardSettings, CardUpdateMetadata, ElementInsertion,
    IdempotencyKey, PartialCardElement, UpdateSequence,
};
use crate::id::{AppId, CardId, ElementId};
use crate::service::cardkit::v1::{
    BatchUpdateCardReqBody, CardKitMutationResp, ContentCardElementReqBody,
    CreateCardElementReqBody, DeleteCardElementReqBody, PatchCardElementReqBody,
    SettingsCardReqBody, UpdateCardElementReqBody, UpdateCardReqBody,
};
use crate::service::common::validate_tenant_json;
use crate::{ApiResp, LarkClient, LarkError, RequestOption, SubmissionState};

/// The request that owns the current sequence. Only the enclosing session
/// can submit it. Persist the whole session, including its entity identity.
#[derive(Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum PendingUpdate {
    /// Replace all card contents.
    Document { body: UpdateCardReqBody },
    /// Change settings such as streaming mode.
    Settings { body: SettingsCardReqBody },
    /// Insert one or more elements.
    Insert { body: CreateCardElementReqBody },
    /// Replace a single element.
    Replace {
        element_id: ElementId,
        body: UpdateCardElementReqBody,
    },
    /// Change selected element fields.
    Patch {
        element_id: ElementId,
        body: PatchCardElementReqBody,
    },
    /// Delete a single element.
    Delete {
        element_id: ElementId,
        body: DeleteCardElementReqBody,
    },
    /// Apply several actions with a single sequence.
    Batch { body: BatchUpdateCardReqBody },
    /// Replace the entire text of a plain-text or Markdown element.
    Content {
        element_id: ElementId,
        body: ContentCardElementReqBody,
    },
}

redacted_debug!(PendingUpdate);

impl PendingUpdate {
    fn parts(&self) -> (UpdateSequence, Option<&IdempotencyKey>) {
        match self {
            Self::Document { body } => (body.sequence, body.uuid.as_ref()),
            Self::Settings { body } => (body.sequence, body.uuid.as_ref()),
            Self::Insert { body } => (body.sequence, body.uuid.as_ref()),
            Self::Replace { body, .. } => (body.sequence, body.uuid.as_ref()),
            Self::Patch { body, .. } => (body.sequence, body.uuid.as_ref()),
            Self::Delete { body, .. } => (body.sequence, body.uuid.as_ref()),
            Self::Batch { body } => (body.sequence, body.uuid.as_ref()),
            Self::Content { body, .. } => (body.sequence, body.uuid.as_ref()),
        }
    }

    /// Return the original ordering and idempotency data. A direct REST
    /// request can omit the UUID. Sessions always require it.
    pub fn metadata(&self) -> Result<CardUpdateMetadata, LarkError> {
        let (sequence, key) = self.parts();
        let key = key.ok_or_else(|| LarkError::missing_parameter("uuid"))?;
        Ok(CardUpdateMetadata::new(key.clone(), sequence))
    }

    fn validate(&self) -> Result<(), LarkError> {
        match self {
            Self::Document { body } => body.validate(),
            Self::Settings { body } => body.validate(),
            Self::Insert { body } => body.validate(),
            Self::Replace { body, .. } => body.validate(),
            Self::Patch { body, .. } => body.validate(),
            Self::Delete { .. } => Ok(()),
            Self::Batch { body } => body.validate(),
            Self::Content { body, .. } => body.validate(),
        }
    }

    async fn send(
        &self,
        client: &LarkClient,
        card_id: &CardId,
        option: &RequestOption,
    ) -> Result<CardKitMutationResp, LarkError> {
        let kit = client.cardkit();
        match self {
            Self::Document { body } => kit.card.update(card_id, body, option).await,
            Self::Settings { body } => kit.card.settings(card_id, body, option).await,
            Self::Insert { body } => kit.card_element.create(card_id, body, option).await,
            Self::Replace { element_id, body } => {
                kit.card_element
                    .update(card_id, element_id, body, option)
                    .await
            }
            Self::Patch { element_id, body } => {
                kit.card_element
                    .patch(card_id, element_id, body, option)
                    .await
            }
            Self::Delete { element_id, body } => {
                kit.card_element
                    .delete(card_id, element_id, body, option)
                    .await
            }
            Self::Batch { body } => kit.card.batch_update(card_id, body, option).await,
            Self::Content { element_id, body } => {
                kit.card_element
                    .content(card_id, element_id, body, option)
                    .await
            }
        }
    }
}

/// Last successful mutation. A reconciled operation has no HTTP diagnostics.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateConfirmation {
    /// The sequence and UUID that were confirmed.
    pub metadata: CardUpdateMetadata,
    /// Response status when available.
    pub status: Option<u16>,
    /// Platform log ID when available.
    pub log_id: Option<String>,
    /// HTTP request ID when available.
    pub request_id: Option<String>,
}

redacted_debug!(UpdateConfirmation);

// An explicit credential can rotate. Only non-secret identity metadata
// is retained, and the application must verify the credential's owner.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EntityOwner {
    app: AppId,
    tenant: Option<String>,
}

impl EntityOwner {
    fn validate_identity(client: &LarkClient, option: &RequestOption) -> Result<(), LarkError> {
        if option.user_access_token.is_some() || option.app_access_token.is_some() {
            return Err(LarkError::unsupported(
                "access_token",
                "use the creating application's tenant access token",
            ));
        }
        if option
            .tenant_key
            .as_deref()
            .is_some_and(|s| s.trim().is_empty())
        {
            return Err(LarkError::invalid_parameter("tenant_key"));
        }
        validate_tenant_json(client.config(), option)
    }

    pub(super) fn from_client(
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<Self, LarkError> {
        Self::validate_identity(client, option)?;
        Ok(Self {
            app: client.config().app_id().parse()?,
            tenant: option.tenant_key.clone(),
        })
    }

    pub(super) fn check(
        &self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        Self::validate_identity(client, option)?;
        if self.app.as_str() != client.config().app_id() || self.tenant != option.tenant_key {
            return Err(LarkError::conflict(
                "sender",
                "keep the creating app and tenant",
            ));
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(
    tag = "state",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum Position {
    Ready(UpdateSequence),
    Pending(PendingUpdate),
    Exhausted,
}

/// Owned update state for one entity. Store it securely before each write and
/// after confirmation. Restoring a pending write treats it as unconfirmed
/// because the process may have stopped after submitting it.
///
/// The application coordinates one writer across processes. The SDK never
/// generates keys, persists credentials or automatically replays mutations.
#[derive(Serialize)]
pub struct CardKitUpdateSession {
    card_id: CardId,
    created_at: Option<SystemTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) owner: Option<EntityOwner>,
    position: Position,
    last_confirmation: Option<UpdateConfirmation>,
    #[serde(skip)]
    prepared: bool,
}

redacted_debug!(CardKitUpdateSession);

impl<'de> Deserialize<'de> for CardKitUpdateSession {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Saved {
            card_id: CardId,
            created_at: Option<SystemTime>,
            owner: Option<EntityOwner>,
            position: Position,
            last_confirmation: Option<UpdateConfirmation>,
        }

        let saved = Saved::deserialize(deserializer)?;
        let session = Self {
            card_id: saved.card_id,
            created_at: saved.created_at,
            owner: saved.owner,
            position: saved.position,
            last_confirmation: saved.last_confirmation,
            prepared: false,
        };
        session
            .validate_checkpoint()
            .map_err(serde::de::Error::custom)?;
        Ok(session)
    }
}

pub(super) fn check_lifetime(created_at: SystemTime) -> Result<(), LarkError> {
    let age = SystemTime::now()
        .duration_since(created_at)
        .map_err(|_| LarkError::invalid_parameter("created_at"))?;
    if age >= Duration::from_secs(14 * 24 * 60 * 60) {
        return Err(LarkError::out_of_range(
            "created_at",
            "the CardKit entity has expired",
        ));
    }
    Ok(())
}

impl CardKitUpdateSession {
    /// Start at sequence one for a newly created entity.
    pub fn new(card_id: CardId) -> Self {
        Self::resume(card_id, UpdateSequence::FIRST)
    }

    /// Start from a confirmed next sequence. Do not use this to discard a
    /// pending request after a timeout or cancellation.
    pub fn resume(card_id: CardId, next: UpdateSequence) -> Self {
        Self {
            card_id,
            created_at: None,
            owner: None,
            position: Position::Ready(next),
            last_confirmation: None,
            prepared: false,
        }
    }

    /// Record the creation time to enforce the documented 14-day lifetime.
    #[must_use]
    pub fn with_creation_time(mut self, created_at: SystemTime) -> Self {
        self.created_at = Some(created_at);
        self
    }

    /// Pin the creating app and explicit tenant before saving the first
    /// checkpoint. No credential is saved. The first submission also binds
    /// an unbound session, but an earlier checkpoint without an owner cannot
    /// safely retry an unconfirmed update. Reconcile it independently.
    pub fn bind_owner(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<(), LarkError> {
        if let Some(owner) = &self.owner {
            return owner.check(client, option);
        }
        if self.is_unconfirmed() {
            return Err(LarkError::missing_parameter("owner"));
        }
        self.owner = Some(EntityOwner::from_client(client, option)?);
        Ok(())
    }

    /// The only entity this session updates.
    pub fn card_id(&self) -> &CardId {
        &self.card_id
    }

    /// Creation time, when the caller or delivery helper recorded it.
    pub fn created_at(&self) -> Option<SystemTime> {
        self.created_at
    }

    /// The pending or next sequence, or None after confirming i32::MAX.
    pub fn next_sequence(&self) -> Option<UpdateSequence> {
        match &self.position {
            Position::Ready(next) => Some(*next),
            Position::Pending(update) => Some(update.parts().0),
            Position::Exhausted => None,
        }
    }

    /// The exact operation, available before I/O and until it is resolved.
    pub fn pending(&self) -> Option<&PendingUpdate> {
        match &self.position {
            Position::Pending(update) => Some(update),
            _ => None,
        }
    }

    /// True after cancellation, a possible submission or restoring a pending
    /// operation. Even a subsequent rejection leaves the first outcome unknown.
    pub fn is_unconfirmed(&self) -> bool {
        self.pending().is_some() && !self.prepared
    }

    /// The last confirmed write, without private response bytes.
    pub fn last_confirmation(&self) -> Option<&UpdateConfirmation> {
        self.last_confirmation.as_ref()
    }

    fn validate_checkpoint(&self) -> Result<(), LarkError> {
        if let Some(last) = &self.last_confirmation {
            if last.metadata.sequence.next() != self.next_sequence()
                || last
                    .status
                    .is_some_and(|status| !(200..300).contains(&status))
            {
                return Err(LarkError::conflict(
                    "sequence",
                    "inconsistent confirmed update",
                ));
            }
        } else if self.next_sequence().is_none() {
            return Err(LarkError::missing_parameter("last_confirmation"));
        }
        if let Some(update) = self.pending() {
            self.validate_update(update)?;
            // Stored data did not pass through the immutable document constructor.
            if let PendingUpdate::Document { body } = update {
                let data = body
                    .card
                    .as_ref()
                    .and_then(|card| card.data.as_deref())
                    .ok_or_else(|| LarkError::missing_parameter("data"))?;
                let draft =
                    serde_json::from_str(data).map_err(|_| LarkError::invalid_parameter("data"))?;
                CardDocument::new(draft).map_err(|_| LarkError::invalid_parameter("data"))?;
            }
        }
        Ok(())
    }

    fn validate_update(&self, update: &PendingUpdate) -> Result<(), LarkError> {
        let metadata = update.metadata()?;
        if self
            .last_confirmation
            .as_ref()
            .is_some_and(|last| last.metadata.idempotency_key == metadata.idempotency_key)
        {
            return Err(LarkError::conflict(
                "uuid",
                "use a new UUID for a different update",
            ));
        }
        update.validate()
    }

    fn check_time(&self) -> Result<(), LarkError> {
        if let Some(created) = self.created_at {
            check_lifetime(created)?;
        }
        Ok(())
    }

    fn available(&self) -> Result<UpdateSequence, LarkError> {
        match self.position {
            Position::Ready(next) => Ok(next),
            Position::Pending(_) => Err(LarkError::conflict(
                "pending",
                "resolve the existing update first",
            )),
            Position::Exhausted => Err(LarkError::out_of_range(
                "sequence",
                "CardKit sequence is exhausted",
            )),
        }
    }

    fn prepare(&mut self, update: PendingUpdate) -> Result<(), LarkError> {
        self.validate_update(&update)?;
        self.position = Position::Pending(update);
        self.prepared = true;
        Ok(())
    }

    /// Prepare a full replacement of the same entity.
    pub fn prepare_document(
        &mut self,
        document: &CardDocument,
        key: IdempotencyKey,
    ) -> Result<(), LarkError> {
        let metadata = CardUpdateMetadata::new(key, self.available()?);
        self.prepare(PendingUpdate::Document {
            body: document.update_request(&metadata)?,
        })
    }

    /// Prepare a complete text snapshot, even when only a suffix changed.
    pub fn prepare_content(
        &mut self,
        element_id: &ElementId,
        content: impl Into<String>,
        key: IdempotencyKey,
    ) -> Result<(), LarkError> {
        let sequence = self.available()?;
        self.prepare(PendingUpdate::Content {
            element_id: element_id.clone(),
            body: ContentCardElementReqBody {
                uuid: Some(key),
                sequence,
                content: Some(content.into()),
            },
        })
    }

    /// Prepare settings such as turning off streaming mode.
    pub fn prepare_settings(
        &mut self,
        settings: &CardSettings,
        key: IdempotencyKey,
    ) -> Result<(), LarkError> {
        let sequence = self.available()?;
        self.prepare(PendingUpdate::Settings {
            body: SettingsCardReqBody {
                uuid: Some(key),
                sequence,
                settings: Some(settings.encoded_data()?),
            },
        })
    }

    /// Prepare an ordered element insertion.
    pub fn prepare_insert(
        &mut self,
        insertion: &ElementInsertion,
        key: IdempotencyKey,
    ) -> Result<(), LarkError> {
        let sequence = self.available()?;
        self.prepare(PendingUpdate::Insert {
            body: CreateCardElementReqBody {
                r#type: Some(insertion.position.wire_value().to_owned()),
                target_element_id: insertion.target_element_id.clone(),
                elements: Some(insertion.encoded_elements()?),
                uuid: Some(key),
                sequence,
            },
        })
    }

    /// Prepare a full element replacement.
    pub fn prepare_element(
        &mut self,
        element_id: &ElementId,
        element: &CardElement,
        key: IdempotencyKey,
    ) -> Result<(), LarkError> {
        let sequence = self.available()?;
        self.prepare(PendingUpdate::Replace {
            element_id: element_id.clone(),
            body: UpdateCardElementReqBody {
                uuid: Some(key),
                sequence,
                element: Some(element.encoded_data()?),
            },
        })
    }

    /// Prepare a partial element replacement.
    pub fn prepare_patch(
        &mut self,
        element_id: &ElementId,
        patch: &PartialCardElement,
        key: IdempotencyKey,
    ) -> Result<(), LarkError> {
        let sequence = self.available()?;
        self.prepare(PendingUpdate::Patch {
            element_id: element_id.clone(),
            body: PatchCardElementReqBody {
                uuid: Some(key),
                sequence,
                partial_element: Some(patch.encoded_data()?),
            },
        })
    }

    /// Prepare deletion of one element.
    pub fn prepare_delete(
        &mut self,
        element_id: &ElementId,
        key: IdempotencyKey,
    ) -> Result<(), LarkError> {
        let sequence = self.available()?;
        self.prepare(PendingUpdate::Delete {
            element_id: element_id.clone(),
            body: DeleteCardElementReqBody {
                uuid: Some(key),
                sequence,
            },
        })
    }

    /// Prepare a batch using exactly one sequence and one UUID.
    pub fn prepare_batch(
        &mut self,
        actions: impl IntoIterator<Item = CardBatchAction>,
        key: IdempotencyKey,
    ) -> Result<(), LarkError> {
        let sequence = self.available()?;
        let actions = actions
            .into_iter()
            .map(|action| action.encoded_data())
            .collect::<Result<Vec<_>, _>>()?;
        self.prepare(PendingUpdate::Batch {
            body: BatchUpdateCardReqBody {
                uuid: Some(key),
                sequence,
                actions: Some(serde_json::to_string(&actions).map_err(LarkError::json_encode)?),
            },
        })
    }

    /// Submit a freshly prepared operation once. A definite first rejection
    /// frees the sequence. Cancellation keeps the original operation locked.
    pub async fn submit(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<CardKitMutationResp, LarkError> {
        let result = self.submit_prepared(client, option).await;
        if result.is_err() && self.prepared {
            self.confirm_not_applied()?;
        }
        result
    }

    // Streams retain a rejected final snapshot so finish can resume it.
    pub(super) async fn submit_prepared(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<CardKitMutationResp, LarkError> {
        if !self.prepared {
            return Err(LarkError::conflict(
                "pending",
                "prepare a new operation or reconcile a prior submission",
            ));
        }
        self.transmit(client, option).await
    }

    /// Explicitly retry only the locked request, preserving every field.
    /// CardKit documents no deduplication window. Reconcile instead if a
    /// replay is unsafe or the application cannot verify the original identity.
    pub async fn retry(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<CardKitMutationResp, LarkError> {
        if !self.is_unconfirmed() {
            return Err(LarkError::conflict(
                "pending",
                "no unconfirmed operation to retry",
            ));
        }
        self.transmit(client, option).await
    }

    async fn transmit(
        &mut self,
        client: &LarkClient,
        option: &RequestOption,
    ) -> Result<CardKitMutationResp, LarkError> {
        self.check_time()?;
        let binding = self.owner.is_none();
        self.bind_owner(client, option)?;
        let first = self.prepared;
        self.prepared = false;
        let update = self
            .pending()
            .ok_or_else(|| LarkError::missing_parameter("pending"))?;
        let metadata = update.metadata()?;
        let result = update.send(client, &self.card_id, option).await;
        match &result {
            Ok(response) => self.confirm(metadata, Some(&response.api_resp)),
            Err(error)
                if first
                    && matches!(
                        error.submission_state(),
                        SubmissionState::Rejected | SubmissionState::NotSubmitted
                    ) =>
            {
                if binding {
                    self.owner = None;
                }
                self.prepared = true;
            }
            Err(_) => {}
        }
        result
    }

    /// Advance only after independently verifying that the pending write took effect.
    pub fn confirm_applied(&mut self) -> Result<(), LarkError> {
        if !self.is_unconfirmed() {
            return Err(LarkError::conflict("pending", "no unconfirmed operation"));
        }
        let update = self
            .pending()
            .ok_or_else(|| LarkError::missing_parameter("pending"))?;
        self.confirm(update.metadata()?, None);
        Ok(())
    }

    /// Release a prepared operation, or one independently verified to have
    /// had no effect. Never use a timeout alone as proof of non-submission.
    pub fn confirm_not_applied(&mut self) -> Result<(), LarkError> {
        let update = self
            .pending()
            .ok_or_else(|| LarkError::missing_parameter("pending"))?;
        self.position = Position::Ready(update.parts().0);
        self.prepared = false;
        Ok(())
    }

    fn confirm(&mut self, metadata: CardUpdateMetadata, response: Option<&ApiResp>) {
        self.position = metadata
            .sequence
            .next()
            .map_or(Position::Exhausted, Position::Ready);
        self.last_confirmation = Some(UpdateConfirmation {
            metadata,
            status: response.map(|r| r.status_code),
            log_id: response.and_then(ApiResp::log_id).map(str::to_owned),
            request_id: response.and_then(ApiResp::request_id).map(str::to_owned),
        });
    }
}
