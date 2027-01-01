use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::card::{template::TemplateMessage, v1};
use crate::error::{EventError, JsonError, LarkError};
use crate::id::{ChatId, MessageId, OpenId, ReceivedId, UnionId, UserId};

use super::callback::{
    CallbackAction, CallbackCard, CallbackContext, CallbackOperator, CardActionToken,
    CardActionTriggerRequest, Toast,
};
use super::{
    DispatchPipeline, EventReq, EventResp, PipelineOutcome, SignAlgorithm,
    WebhookCredentialsProvider, before_card_deadline, card_deadline, recover_webhook,
};

/// Return type for card action handlers.
///
/// Handlers can return either a JSON value (served as HTTP 200) or a
/// [`CustomResp`] with a custom HTTP status code and body.
#[derive(Clone)]
pub enum CardHandlerResult {
    Json(crate::JsonValue),
    Custom(CustomResp),
}

redacted_debug!(CardHandlerResult);

impl From<crate::JsonValue> for CardHandlerResult {
    fn from(val: crate::JsonValue) -> Self {
        Self::Json(val)
    }
}

impl From<CustomResp> for CardHandlerResult {
    fn from(resp: CustomResp) -> Self {
        Self::Custom(resp)
    }
}

/// Custom card response with an explicit HTTP status code.
#[derive(Clone)]
pub struct CustomResp {
    pub status_code: u16,
    pub body: BTreeMap<String, crate::JsonValue>,
}

redacted_debug!(CustomResp, status_code);

/// A legacy card handler returning a JSON value or custom HTTP response.
pub type CardHandlerFn = ActionHandler<CardHandlerResult>;

type ActionHandler<T> = Arc<
    dyn Fn(CardAction) -> Pin<Box<dyn Future<Output = Result<T, LarkError>> + Send>> + Send + Sync,
>;

#[must_use]
pub struct CardActionHandler {
    pipeline: DispatchPipeline,
    handler: ActionHandler<EventResp>,
}

/// Checked HTTP response for the legacy flat card-action protocol.
///
/// The legacy schema places the original 1.0 document or template fields
/// alongside an optional toast. Modern callbacks use a nested card envelope.
#[derive(Debug, Clone, Default, Serialize)]
#[must_use]
pub struct LegacyCardActionResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    toast: Option<Toast>,
    #[serde(flatten)]
    replacement: Option<LegacyReplacement>,
}

#[derive(Clone, Serialize)]
#[serde(untagged)]
enum LegacyReplacement {
    Raw(v1::CardDocument),
    Template(CallbackCard),
}

redacted_debug!(LegacyReplacement);

impl LegacyCardActionResponse {
    /// Acknowledge the request without a replacement or prompt.
    pub fn acknowledge() -> Self {
        Self::default()
    }

    /// Include a checked toast.
    pub fn toast(mut self, toast: Toast) -> Self {
        self.toast = Some(toast);
        self
    }

    /// Replace an original 1.0 card using its validated document.
    pub fn raw(mut self, document: &v1::CardDocument) -> Self {
        self.replacement = Some(LegacyReplacement::Raw(document.clone()));
        self
    }

    /// Replace a published template with already checked bindings.
    pub fn template<T>(mut self, template: TemplateMessage<T>) -> Self {
        self.replacement = Some(LegacyReplacement::Template(CallbackCard::template(
            template,
        )));
        self
    }
}

/// A legacy card action delivered to an authenticated HTTP handler.
#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CardAction {
    /// App-scoped identity, when present.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_id: ReceivedId<OpenId>,
    /// Tenant-scoped identity, subject to app permissions.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub user_id: ReceivedId<UserId>,
    /// Developer-scoped identity, when present.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub union_id: ReceivedId<UnionId>,
    /// Message that displayed the card.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_message_id: ReceivedId<MessageId>,
    /// Chat in which the message was displayed.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_chat_id: ReceivedId<ChatId>,
    /// Tenant of the actor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tenant_key: Option<String>,
    /// Credential for an explicit delayed card update.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<CardActionToken>,
    /// Legacy top-level timezone, independent of the action fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    /// Control data, including the original action value and form.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<CallbackAction>,
    /// Display host, when supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Optional host-specific delivery mode.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_type: Option<String>,
    /// The original request includes sensitive headers. Never log it.
    #[serde(skip)]
    pub req: Option<EventReq>,
}

redacted_debug!(CardAction);

impl CardAction {
    /// Move the actor, location, token and action into the shared callback
    /// model. The original HTTP request and legacy top-level timezone stay
    /// outside the modern wire format.
    pub fn into_trigger(self) -> CardActionTriggerRequest {
        let operator = (!self.open_id.is_missing()
            || !self.user_id.is_missing()
            || !self.union_id.is_missing()
            || self.tenant_key.is_some())
        .then_some(CallbackOperator {
            open_id: self.open_id,
            user_id: self.user_id,
            union_id: self.union_id,
            tenant_key: self.tenant_key,
        });
        let context = (!self.open_message_id.is_missing() || !self.open_chat_id.is_missing())
            .then_some(CallbackContext {
                open_message_id: self.open_message_id,
                open_chat_id: self.open_chat_id,
                ..CallbackContext::default()
            });
        CardActionTriggerRequest {
            operator,
            action: self.action,
            token: self.token,
            host: self.host,
            delivery_type: self.delivery_type,
            legacy_timezone: self.timezone,
            context,
            ..CardActionTriggerRequest::default()
        }
    }
}

impl CardActionHandler {
    /// Receive a signed legacy action and return a checked, flat response.
    pub fn new<F, Fut>(
        verification_token: impl Into<String>,
        event_encrypt_key: impl Into<String>,
        handler: F,
    ) -> Self
    where
        F: Fn(CardAction) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<LegacyCardActionResponse, LarkError>> + Send + 'static,
    {
        Self::with_response(
            verification_token.into(),
            event_encrypt_key.into(),
            handler,
            EventResp::success,
        )
    }

    /// Low-level JSON response with HTTP 200. The caller owns the wire shape.
    pub fn new_json<F, Fut, T>(
        verification_token: impl Into<String>,
        event_encrypt_key: impl Into<String>,
        handler: F,
    ) -> Self
    where
        F: Fn(CardAction) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<T, LarkError>> + Send + 'static,
        T: Into<crate::JsonValue> + Send + 'static,
    {
        Self::with_response(
            verification_token.into(),
            event_encrypt_key.into(),
            handler,
            |value| EventResp::success(value.into()),
        )
    }

    /// Return an already serialized legacy card response with HTTP 200.
    ///
    /// `Some(body)` sends the supplied UTF-8 text as JSON without validation
    /// or re-encoding. Only return trusted response bodies. `None` acknowledges
    /// the action with `{"msg":"success"}` and leaves the card unchanged.
    /// Use [`Self::new_json`] for values that still need JSON serialization.
    pub fn new_raw<F, Fut>(
        verification_token: impl Into<String>,
        event_encrypt_key: impl Into<String>,
        handler: F,
    ) -> Self
    where
        F: Fn(CardAction) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Option<String>, LarkError>> + Send + 'static,
    {
        Self::with_response(
            verification_token.into(),
            event_encrypt_key.into(),
            handler,
            |body| {
                Ok(EventResp::json_bytes(
                    200,
                    match body {
                        Some(text) => text.into_bytes(),
                        None => br#"{"msg":"success"}"#.to_vec(),
                    },
                ))
            },
        )
    }

    /// Create a card action handler that can return a [`CustomResp`] with a
    /// custom HTTP status code and body.
    pub fn new_custom<F, Fut>(
        verification_token: impl Into<String>,
        event_encrypt_key: impl Into<String>,
        handler: F,
    ) -> Self
    where
        F: Fn(CardAction) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<CardHandlerResult, LarkError>> + Send + 'static,
    {
        Self::with_response(
            verification_token.into(),
            event_encrypt_key.into(),
            handler,
            |result| match result {
                CardHandlerResult::Json(value) => EventResp::success(value),
                CardHandlerResult::Custom(custom) => {
                    let mut response = EventResp::success(custom.body)?;
                    if custom.status_code != 0 {
                        response.status_code = custom.status_code;
                    }
                    Ok(response)
                }
            },
        )
    }

    fn with_response<F, Fut, T>(
        verification_token: String,
        event_encrypt_key: String,
        handler: F,
        respond: fn(T) -> Result<EventResp, LarkError>,
    ) -> Self
    where
        F: Fn(CardAction) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<T, LarkError>> + Send + 'static,
        T: 'static,
    {
        Self {
            pipeline: DispatchPipeline::new(
                verification_token,
                event_encrypt_key,
                SignAlgorithm::Sha1,
            ),
            handler: Arc::new(move |action| {
                let future = handler(action);
                Box::pin(async move { respond(future.await.map_err(super::handler_error)?) })
            }),
        }
    }

    /// Register a local credential snapshot provider without invoking it.
    /// Each HTTP request uses one complete snapshot before parsing/decryption.
    pub fn with_webhook_credentials_provider(
        mut self,
        provider: Arc<dyn WebhookCredentialsProvider>,
    ) -> Self {
        self.pipeline.credentials_provider = Some(provider);
        self
    }

    /// Skip card signatures while retaining configured challenge-token checks.
    pub fn skip_sign_verify(mut self) -> Self {
        self.pipeline.skip_sign_verify = true;
        self
    }

    /// Authenticate and dispatch a legacy card action. A handler panic that
    /// unwinds returns a fixed HTTP 500 response without the panic payload.
    ///
    /// Use a Tokio runtime with the time driver enabled for the three-second
    /// response deadline.
    pub async fn handle(&self, req: EventReq) -> EventResp {
        recover_webhook(async {
            match before_card_deadline(card_deadline(), self.do_handle(req)).await {
                Ok(resp) => resp,
                Err(e) => {
                    tracing::error!("card action handler error: {e}");
                    EventResp::error(500, &e.to_string())
                }
            }
        })
        .await
    }

    async fn do_handle(&self, req: EventReq) -> Result<EventResp, LarkError> {
        let (body_str, req) = match self.pipeline.process(req)? {
            PipelineOutcome::Challenge(resp) => return Ok(resp),
            PipelineOutcome::Event { body_str, req } => (body_str, req),
        };

        let mut action: CardAction = serde_json::from_str(&body_str)
            .map_err(|error| EventError::Callback(JsonError::decode(error).redacted()))?;
        action.req = Some(req);

        (self.handler)(action).await
    }
}
