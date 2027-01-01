use super::super::{MessageRespData, Recipient, SyncToChatInfo};
use super::{Destination, ForwardTarget, SendMessage};
use crate::error::{ParameterKind, ResponseFieldFailure};
use crate::id::{ChatId, MessageId, MessageIds, ThreadId};
use crate::{ApiResp, LarkError};

/// A successful message write with a usable message ID. This confirms the
/// platform response, not delivery to a device or a read by the recipient.
#[derive(Clone)]
pub struct MessageReceipt {
    message_id: MessageId,
    data: MessageRespData,
    response: ApiResp,
}

redacted_debug!(MessageReceipt);

impl MessageReceipt {
    pub(in super::super) fn for_send(
        response: ApiResp,
        data: Option<MessageRespData>,
        request: &SendMessage,
    ) -> Result<Self, LarkError> {
        let recipient = match request.destination() {
            Destination::Create(recipient) => Some(ForwardTarget::Recipient(recipient)),
            Destination::Reply { .. } => None,
        };
        let receipt = Self::confirmed(response, data, recipient)?;
        receipt.check(
            "data.chat_id",
            request.expected_chat.as_ref(),
            receipt.chat_id(),
        )?;
        receipt.check(
            "data.root_id",
            request.expected_root.as_ref(),
            receipt.root_id(),
        )?;
        Ok(receipt)
    }

    pub(in super::super) fn confirmed(
        response: ApiResp,
        data: Option<MessageRespData>,
        target: Option<ForwardTarget<'_>>,
    ) -> Result<Self, LarkError> {
        let data = data.ok_or_else(|| response.missing_field("data"))?;
        let message_id = Location::Direct
            .validate(&response, data.identifiers(), target)?
            .clone();
        Ok(Self {
            message_id,
            data,
            response,
        })
    }

    pub(in super::super) fn check_merged(
        response: &ApiResp,
        message: &super::super::Message,
        target: ForwardTarget<'_>,
    ) -> Result<(), LarkError> {
        Location::Merged.validate(response, message.identifiers(), Some(target))?;
        Ok(())
    }

    fn check<T: Eq>(
        &self,
        field: &'static str,
        expected: Option<&T>,
        actual: Option<&T>,
    ) -> Result<(), LarkError> {
        if let Some(expected) = expected {
            let actual = actual.ok_or_else(|| self.response.missing_field(field))?;
            if actual != expected {
                return Err(self
                    .response
                    .invalid_field(field, ResponseFieldFailure::Conflict));
            }
        }
        Ok(())
    }

    /// The confirmed message ID. Use this as the parent of a new reply.
    pub fn message_id(&self) -> &MessageId {
        &self.message_id
    }

    /// The chat in the response, if supplied.
    pub fn chat_id(&self) -> Option<&ChatId> {
        self.data.chat_id.valid()
    }

    /// Root of the conversation or topic, if supplied.
    pub fn root_id(&self) -> Option<&MessageId> {
        self.data.root_id.valid()
    }

    /// Platform parent. In a topic this can be the root even when replying to another message.
    pub fn parent_id(&self) -> Option<&MessageId> {
        self.data.parent_id.valid()
    }

    /// Only a thread returned by the platform. A parent, root or synchronized
    /// copy does not imply that this message belongs to that thread.
    pub fn thread_id(&self) -> Option<&ThreadId> {
        self.data.thread_id.valid()
    }

    /// The upper message ID returned by the platform.
    pub fn upper_message_id(&self) -> Option<&MessageId> {
        self.data.upper_message_id.valid()
    }

    /// Link to a synchronized chat copy when provided.
    pub fn sync_to_chat_info(&self) -> Option<&SyncToChatInfo> {
        self.data.sync_to_chat_info.as_ref()
    }

    /// All returned message data, including content and optional fields.
    pub fn data(&self) -> &MessageRespData {
        &self.data
    }

    /// HTTP status, diagnostic IDs and the original private response bytes.
    pub fn api_resp(&self) -> &ApiResp {
        &self.response
    }
}

// A malformed response is never an input error that the caller can correct
// and resubmit. Preserve the same validation rules as received messages.
#[derive(Clone, Copy)]
enum Location {
    Direct,
    Merged,
}

impl Location {
    fn validate<'a>(
        self,
        response: &ApiResp,
        identifiers: Result<MessageIds<'a>, LarkError>,
        target: Option<ForwardTarget<'_>>,
    ) -> Result<&'a MessageId, LarkError> {
        let ids = identifiers.map_err(|error| match error {
            LarkError::IllegalParam(error) if error.kind == ParameterKind::Missing => {
                response.missing_field(self.field(error.field))
            }
            LarkError::IllegalParam(error) => {
                response.invalid_field(self.field(error.field), ResponseFieldFailure::Invalid)
            }
            _ => response.invalid_field(self.field(""), ResponseFieldFailure::Invalid),
        })?;
        let field = match target {
            Some(ForwardTarget::Recipient(Recipient::Chat(expected)))
                if ids.chat_id().is_some_and(|id| id != expected) =>
            {
                "chat_id"
            }
            Some(ForwardTarget::Thread(expected))
                if ids.thread_id().is_some_and(|id| id != expected) =>
            {
                "thread_id"
            }
            _ => return Ok(ids.message_id()),
        };
        Err(response.invalid_field(self.field(field), ResponseFieldFailure::Conflict))
    }

    fn field(self, name: &str) -> &'static str {
        let (direct, merged) = match name {
            "message_id" => ("data.message_id", "data.message.message_id"),
            "chat_id" => ("data.chat_id", "data.message.chat_id"),
            "parent_id" => ("data.parent_id", "data.message.parent_id"),
            "root_id" => ("data.root_id", "data.message.root_id"),
            "thread_id" => ("data.thread_id", "data.message.thread_id"),
            "upper_message_id" => ("data.upper_message_id", "data.message.upper_message_id"),
            "related_message_id" => (
                "data.sync_to_chat_info.related_message_id",
                "data.message.sync_to_chat_info.related_message_id",
            ),
            "sync_to_chat_info.thread_id" => (
                "data.sync_to_chat_info.thread_id",
                "data.message.sync_to_chat_info.thread_id",
            ),
            _ => ("data", "data.message"),
        };
        match self {
            Self::Direct => direct,
            Self::Merged => merged,
        }
    }
}
