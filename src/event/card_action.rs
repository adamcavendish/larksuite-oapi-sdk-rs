use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::error::{EventError, JsonError, LarkError};
use crate::id::{ChatId, MessageId, OpenId, ReceivedId, UnionId, UserId};

use super::callback::CallbackAction;
use super::{
    DispatchPipeline, EventReq, EventResp, PipelineOutcome, SignAlgorithm,
    WebhookCredentialsProvider, recover_webhook,
};

/// Return type for card action handlers.
///
/// Handlers can return either a JSON value (served as HTTP 200) or a
/// [`CustomResp`] with a custom HTTP status code and body.
#[derive(Debug, Clone)]
pub enum CardHandlerResult {
    Json(crate::JsonValue),
    Custom(CustomResp),
}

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
#[derive(Debug, Clone)]
pub struct CustomResp {
    pub status_code: u16,
    pub body: BTreeMap<String, crate::JsonValue>,
}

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

#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CardAction {
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_id: ReceivedId<OpenId>,
    /// Developer-scoped identifier, when the callback provides it.
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub union_id: ReceivedId<UnionId>,
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub user_id: ReceivedId<UserId>,
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_message_id: ReceivedId<MessageId>,
    #[serde(default, skip_serializing_if = "ReceivedId::is_missing")]
    pub open_chat_id: ReceivedId<ChatId>,
    #[serde(default)]
    pub tenant_key: String,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub timezone: String,
    #[serde(default)]
    pub action: CallbackAction,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub delivery_type: String,
    /// The raw HTTP request that delivered this card action.
    /// Populated by [`CardActionHandler`] before calling the handler.
    #[serde(skip)]
    pub req: Option<EventReq>,
}

redacted_debug!(CardAction);

impl CardActionHandler {
    /// Create a card action handler that returns a JSON response with HTTP 200.
    pub fn new<F, Fut, T>(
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
    /// Use [`Self::new`] for values that still need JSON serialization.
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
    pub async fn handle(&self, req: EventReq) -> EventResp {
        recover_webhook(async {
            match self.do_handle(req).await {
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

        let parsed: crate::JsonValue = serde_json::from_str(&body_str)
            .map_err(|e| EventError::Body(JsonError::decode(e).redacted()))?;

        let mut action: CardAction = serde_json::from_value(parsed.into())
            .map_err(|e| EventError::Callback(JsonError::decode(e).redacted()))?;
        action.req = Some(req);

        (self.handler)(action).await
    }
}
