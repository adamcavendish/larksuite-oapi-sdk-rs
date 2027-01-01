use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use serde::de::DeserializeOwned;

use crate::event::{CardActionTriggerResponse, EventDispatcher};
use crate::events::common::decode_payload;
use crate::events::im::{
    P2ChatMemberBotAddedV1, P2ChatMemberBotDeletedV1, P2MessageReactionCreatedV1,
    P2MessageReactionDeletedV1, P2MessageReceiveV1,
};
use crate::{EventError, LarkClient, LarkError, RequestOption};

use super::state::{ChannelState, DeliveryOutcome};
use super::types::{
    BotMembership, BotMembershipAction, ChannelContext, ChannelEvent, NormalizedCardAction,
    NormalizedMessage, NormalizedReaction, ReactionAction, RejectEvent, RejectReason,
};

const CARD_ACTION: &str = "card.action.trigger";

type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
type Handler<T> = Arc<dyn Fn(T) -> BoxFuture<Result<(), LarkError>> + Send + Sync>;
type CardResponder = Arc<
    dyn Fn(Arc<NormalizedCardAction>) -> BoxFuture<Result<CardActionTriggerResponse, LarkError>>
        + Send
        + Sync,
>;

#[derive(Default)]
pub(super) struct ChannelHandlers {
    pub(super) messages: Vec<Handler<Arc<NormalizedMessage>>>,
    pub(super) reactions: Vec<Handler<Arc<NormalizedReaction>>>,
    pub(super) bot_memberships: Vec<Handler<Arc<BotMembership>>>,
    pub(super) card_actions: Vec<Handler<Arc<NormalizedCardAction>>>,
    pub(super) responders: Vec<CardResponder>,
    pub(super) rejected: Vec<Handler<Arc<RejectEvent>>>,
    pub(super) observers: Vec<Handler<ChannelEvent>>,
}

// Keep the authenticated envelope until the app and tenant have been checked.
// The caller's dispatcher retains all unrelated routes.
fn register<T, F, Fut>(
    dispatcher: EventDispatcher,
    key: &'static str,
    state: &Arc<ChannelState>,
    handler: F,
) -> Result<EventDispatcher, LarkError>
where
    T: DeserializeOwned + Send + 'static,
    F: Fn(ChannelContext, T) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<(), LarkError>> + Send + 'static,
{
    if dispatcher.has_event_handler(key) || dispatcher.has_callback_handler(key) {
        return Err(LarkError::conflict(
            key,
            "channel event already has a dispatcher handler",
        ));
    }
    let state = Arc::clone(state);
    let handler = Arc::new(handler);
    Ok(dispatcher.on_customized_event(key, move |_, body| {
        let state = Arc::clone(&state);
        let handler = Arc::clone(&handler);
        async move {
            let context = state.context(body.header)?;
            handler(context, decode_payload(body.event)?).await
        }
    }))
}

pub(super) fn register_channel_handlers(
    mut dispatcher: EventDispatcher,
    client: LarkClient,
    state: Arc<ChannelState>,
    handlers: Arc<ChannelHandlers>,
) -> Result<EventDispatcher, LarkError> {
    let observe_all = !handlers.observers.is_empty();
    if observe_all || !handlers.messages.is_empty() || !handlers.rejected.is_empty() {
        let message_state = Arc::clone(&state);
        let messages = Arc::clone(&handlers);
        dispatcher = register(
            dispatcher,
            "im.message.receive_v1",
            &state,
            move |context, event| {
                emit_message_event(
                    client.clone(),
                    Arc::clone(&message_state),
                    Arc::clone(&messages),
                    context,
                    event,
                )
            },
        )?;
    }
    if observe_all || !handlers.reactions.is_empty() {
        let reactions = Arc::clone(&handlers);
        dispatcher = register(
            dispatcher,
            "im.message.reaction.created_v1",
            &state,
            move |context, event: P2MessageReactionCreatedV1| {
                emit_reaction_event(
                    Arc::clone(&reactions),
                    NormalizedReaction {
                        context,
                        action: ReactionAction::Created,
                        message_id: event.message_id,
                        emoji_type: event.reaction_type.emoji_type,
                        operator_type: event.operator_type,
                        user_id: event.user_id,
                        app_id: event.app_id,
                        action_time: event.action_time,
                    },
                )
            },
        )?;
        let reactions = Arc::clone(&handlers);
        dispatcher = register(
            dispatcher,
            "im.message.reaction.deleted_v1",
            &state,
            move |context, event: P2MessageReactionDeletedV1| {
                emit_reaction_event(
                    Arc::clone(&reactions),
                    NormalizedReaction {
                        context,
                        action: ReactionAction::Deleted,
                        message_id: event.message_id,
                        emoji_type: event.reaction_type.emoji_type,
                        operator_type: event.operator_type,
                        user_id: event.user_id,
                        app_id: event.app_id,
                        action_time: event.action_time,
                    },
                )
            },
        )?;
    }
    if observe_all || !handlers.bot_memberships.is_empty() {
        let memberships = Arc::clone(&handlers);
        dispatcher = register(
            dispatcher,
            "im.chat.member.bot.added_v1",
            &state,
            move |context, event| {
                emit_bot_membership_event(
                    Arc::clone(&memberships),
                    bot_membership_added(context, event),
                )
            },
        )?;
        let memberships = Arc::clone(&handlers);
        dispatcher = register(
            dispatcher,
            "im.chat.member.bot.deleted_v1",
            &state,
            move |context, event| {
                emit_bot_membership_event(
                    Arc::clone(&memberships),
                    bot_membership_deleted(context, event),
                )
            },
        )?;
    }

    let explicit = dispatcher.has_callback_handler(CARD_ACTION);
    if dispatcher.duplicate_card_responder()
        || handlers.responders.len() + usize::from(explicit) > 1
    {
        return Err(LarkError::conflict(
            CARD_ACTION,
            "configure only one card action responder",
        ));
    }
    let observe_cards = observe_all || !handlers.card_actions.is_empty();
    if !observe_cards && handlers.responders.is_empty() {
        return if explicit {
            dispatcher.scope_card_actions(state.app_id())
        } else {
            Ok(dispatcher)
        };
    }
    if dispatcher.has_event_handler(CARD_ACTION) {
        return Err(LarkError::conflict(
            CARD_ACTION,
            "card action already has a dispatcher event handler",
        ));
    }
    let dispatcher = if explicit {
        dispatcher.observe_card_actions(move |request| {
            emit_card_action_event(
                Arc::clone(&handlers),
                Arc::new(NormalizedCardAction::new(request)),
            )
        })?
    } else {
        dispatcher.on_card_action_trigger(move |request| {
            let handlers = Arc::clone(&handlers);
            async move {
                let action = Arc::new(NormalizedCardAction::new(request));
                emit_card_action_event(Arc::clone(&handlers), Arc::clone(&action)).await?;
                match handlers.responders.first() {
                    Some(respond) => respond(action).await,
                    None => Ok(CardActionTriggerResponse::default()),
                }
            }
        })
    };
    dispatcher.scope_card_actions(state.app_id())
}

pub(super) async fn emit_message_event(
    client: LarkClient,
    state: Arc<ChannelState>,
    handlers: Arc<ChannelHandlers>,
    context: ChannelContext,
    event: P2MessageReceiveV1,
) -> Result<(), LarkError> {
    let mut message = NormalizedMessage::from_event(event)?;
    let tenant_key = context.tenant_key.clone();
    message.context = Some(context);
    let policy = state.policy();
    let delivery = match state.reserve(&tenant_key, &message.message_id, &policy) {
        DeliveryOutcome::Pending => return Err(EventError::DeliveryPending.into()),
        DeliveryOutcome::Duplicate => {
            return emit_rejection(&handlers, message.rejected(RejectReason::Duplicate)).await;
        }
        DeliveryOutcome::Reserved(delivery) => delivery,
    };
    let option = RequestOption {
        tenant_key: Some(tenant_key.clone()),
        ..Default::default()
    };
    let identity = match state.get_bot_identity(&client, &option).await {
        Ok(identity) => identity,
        Err(error) => {
            emit_rejection(
                &handlers,
                message.rejected(RejectReason::IdentityUnavailable),
            )
            .await?;
            return Err(match error {
                LarkError::Event(EventError::BotIdentityCapacity | EventError::ChannelApp) => error,
                _ => EventError::BotIdentityUnavailable.into(),
            });
        }
    };
    if let Some(reason) =
        ChannelState::evaluate_message(&mut message, &identity, &policy, &tenant_key)
    {
        delivery.complete();
        return emit_rejection(&handlers, message.rejected(reason)).await;
    }
    let message = Arc::new(message);
    for handler in &handlers.messages {
        handler(Arc::clone(&message)).await?;
    }
    emit_observers(&handlers, ChannelEvent::Message(message)).await?;
    delivery.complete();
    Ok(())
}

async fn emit_rejection(
    handlers: &ChannelHandlers,
    rejection: RejectEvent,
) -> Result<(), LarkError> {
    let rejection = Arc::new(rejection);
    for handler in &handlers.rejected {
        handler(Arc::clone(&rejection)).await?;
    }
    emit_observers(handlers, ChannelEvent::Rejected(rejection)).await
}

async fn emit_reaction_event(
    handlers: Arc<ChannelHandlers>,
    event: NormalizedReaction,
) -> Result<(), LarkError> {
    let event = Arc::new(event);
    for handler in &handlers.reactions {
        handler(Arc::clone(&event)).await?;
    }
    emit_observers(&handlers, ChannelEvent::Reaction(event)).await
}

async fn emit_bot_membership_event(
    handlers: Arc<ChannelHandlers>,
    event: BotMembership,
) -> Result<(), LarkError> {
    let event = Arc::new(event);
    for handler in &handlers.bot_memberships {
        handler(Arc::clone(&event)).await?;
    }
    emit_observers(&handlers, ChannelEvent::BotMembership(event)).await
}

async fn emit_card_action_event(
    handlers: Arc<ChannelHandlers>,
    event: Arc<NormalizedCardAction>,
) -> Result<(), LarkError> {
    for handler in &handlers.card_actions {
        handler(Arc::clone(&event)).await?;
    }
    emit_observers(&handlers, ChannelEvent::CardAction(event)).await
}

async fn emit_observers(handlers: &ChannelHandlers, event: ChannelEvent) -> Result<(), LarkError> {
    for observer in &handlers.observers {
        observer(event.clone()).await?;
    }
    Ok(())
}

fn bot_membership_added(context: ChannelContext, event: P2ChatMemberBotAddedV1) -> BotMembership {
    BotMembership {
        context,
        action: BotMembershipAction::Added,
        chat_id: event.chat_id,
        operator_id: event.operator_id,
        external: event.external,
        operator_tenant_key: event.operator_tenant_key,
        name: event.name,
        i18n_names: event.i18n_names,
    }
}

fn bot_membership_deleted(
    context: ChannelContext,
    event: P2ChatMemberBotDeletedV1,
) -> BotMembership {
    BotMembership {
        context,
        action: BotMembershipAction::Deleted,
        chat_id: event.chat_id,
        operator_id: event.operator_id,
        external: event.external,
        operator_tenant_key: event.operator_tenant_key,
        name: event.name,
        i18n_names: event.i18n_names,
    }
}
