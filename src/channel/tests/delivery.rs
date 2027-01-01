use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::time::{advance, pause, resume, timeout};

use crate::channel::{
    BotIdentity, BotIdentityCacheConfig, Channel, ChannelDecision, ChannelEvent, ChannelPolicy,
    DmMode, NormalizedMessage, RejectEvent, RejectReason,
};
use crate::event::{CardActionTriggerResponse, EventDispatcher, EventReq, Toast};
use crate::events::im::P2MessageReceiveV1;
use crate::id::PersonId;
use crate::{EventError, JsonValue, LarkClient, LarkError, ParameterKind, RequestOption};

use super::{
    bot, client_for, counting_json_server, dm_message_event, identity_option,
    mentioned_group_event, mock_json_server_with_requests, read_request,
};

const MESSAGE: &str = "im.message.receive_v1";
const CARD: &str = "card.action.trigger";

fn sdk() -> LarkClient {
    LarkClient::builder("app_id", "secret").build().unwrap()
}

fn request(key: &str, tenant: &str, event: Value) -> EventReq {
    EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&json!({
            "schema":"2.0",
            "header":{"event_type":key,"app_id":"app_id","tenant_key":tenant,"event_id":"ev","token":"verify"},
            "event":event,
        })).unwrap(),
        request_uri: "/events".to_owned(),
    }
}

fn message(tenant: &str, body: P2MessageReceiveV1) -> EventReq {
    request(MESSAGE, tenant, serde_json::to_value(body).unwrap())
}

fn action() -> EventReq {
    request(
        CARD,
        "receiver",
        json!({
            "operator":{"tenant_key":"actor"},
            "action":{"tag":"button","value":{"name":"confirm"}},
            "context":{"open_message_id":"om_button"},
        }),
    )
}

fn assert_conflict(result: Result<Channel, LarkError>, route: &'static str) {
    let Err(LarkError::IllegalParam(error)) = result else {
        panic!("expected a conflicting handler");
    };
    assert_eq!(error.field, route);
    assert_eq!(error.kind, ParameterKind::Conflict);
}

#[test]
fn registration_conflicts_are_reported_without_overwriting_routes() {
    let client = sdk();
    let dispatcher = || EventDispatcher::new("", "");
    for existing in [
        dispatcher().on_event(MESSAGE, |_| async { Ok(()) }),
        dispatcher().on_p2_im_message_receive_v1(|_| async { Ok(()) }),
        dispatcher().on_customized_event(MESSAGE, |_, _| async { Ok(()) }),
        dispatcher().on_callback(MESSAGE, |_| async { Ok(JsonValue::default()) }),
    ] {
        assert_conflict(
            Channel::builder(&client, existing)
                .on_message(|_| async { Ok(()) })
                .build(),
            MESSAGE,
        );
    }
    let response = |_| async { Ok(CardActionTriggerResponse::acknowledge()) };
    assert_conflict(
        Channel::builder(&client, dispatcher())
            .respond_to_card_action(response)
            .respond_to_card_action(response)
            .build(),
        CARD,
    );
    let explicit = || {
        dispatcher()
            .on_card_action_trigger(|_| async { Ok(CardActionTriggerResponse::acknowledge()) })
    };
    assert_conflict(
        Channel::builder(&client, explicit())
            .respond_to_card_action(response)
            .build(),
        CARD,
    );
    assert_conflict(
        Channel::builder(
            &client,
            explicit().on_callback(CARD, |_| async { Ok(JsonValue::default()) }),
        )
        .build(),
        CARD,
    );
    assert_conflict(
        Channel::builder(&client, dispatcher().on_event(CARD, |_| async { Ok(()) }))
            .on_card_action(|_| async { Ok(()) })
            .build(),
        CARD,
    );
    for key in [
        "im.message.reaction.created_v1",
        "im.message.reaction.deleted_v1",
        "im.chat.member.bot.added_v1",
        "im.chat.member.bot.deleted_v1",
    ] {
        assert_conflict(
            Channel::builder(&client, dispatcher().on_event(key, |_| async { Ok(()) }))
                .on_event(|_| async { Ok(()) })
                .build(),
            key,
        );
    }
}

#[tokio::test]
async fn channel_observers_and_responder_share_one_action_and_leave_other_routes_intact() {
    let received = Arc::new(Mutex::new(Vec::new()));
    let hits = Arc::new(AtomicUsize::new(0));
    let unrelated = Arc::clone(&hits);
    let dispatcher = EventDispatcher::new("verify", "").on_event(MESSAGE, move |_| {
        unrelated.fetch_add(1, Ordering::SeqCst);
        async { Ok(()) }
    });
    let observer = Arc::clone(&received);
    let responder = Arc::clone(&received);
    let channel = Channel::builder(&sdk(), dispatcher)
        .on_card_action(move |action| {
            observer.lock().unwrap().push(action);
            async { Ok(()) }
        })
        .respond_to_card_action(move |action| {
            responder.lock().unwrap().push(action);
            async { Ok(CardActionTriggerResponse::acknowledge().toast(Toast::new("done")?)) }
        })
        .build()
        .unwrap();
    let dispatcher = channel.dispatcher();
    let response = dispatcher.handle(action()).await;
    assert_eq!(response.status_code, 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&response.body).unwrap(),
        json!({"toast":{"type":"info","content":"done"}})
    );
    {
        let events = received.lock().unwrap();
        assert_eq!(events.len(), 2);
        assert!(Arc::ptr_eq(&events[0], &events[1]));
        let request = events[0].as_request();
        assert_eq!(request.event_id.as_deref(), Some("ev"));
        assert_eq!(request.app_tenant_key.as_deref(), Some("receiver"));
        assert_eq!(
            request.operator.as_ref().unwrap().tenant_key.as_deref(),
            Some("actor")
        );
    }
    assert_eq!(
        dispatcher
            .handle(request(MESSAGE, "receiver", json!({})))
            .await
            .status_code,
        200
    );
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn observers_alone_acknowledge_without_echoing_the_token_or_trusting_body_routing() {
    let (tx, mut deliveries) = tokio::sync::mpsc::unbounded_channel();
    let channel = Channel::builder(&sdk(), EventDispatcher::new("verify", ""))
        .on_event(move |event| {
            tx.send(event).unwrap();
            async { Ok(()) }
        })
        .build()
        .unwrap();
    let body = json!({
        "event_id":"from_body",
        "app_tenant_key":"from_body",
        "token":"update_credential",
        "action":{"tag":"button"}
    });
    let reply = channel
        .dispatcher()
        .handle(request(CARD, "receiver", body))
        .await;
    assert_eq!(reply.status_code, 200);
    assert_eq!(reply.body, b"{}");
    let ChannelEvent::CardAction(action) = deliveries.try_recv().unwrap() else {
        panic!("expected a card action");
    };
    let request = action.as_request();
    assert_eq!(request.event_id.as_deref(), Some("ev"));
    assert_eq!(request.app_tenant_key.as_deref(), Some("receiver"));
    assert_eq!(
        request.token.as_ref().unwrap().as_str(),
        "update_credential"
    );
    assert!(deliveries.try_recv().is_err());
}

#[tokio::test]
async fn dispatcher_owns_the_reply_even_when_channel_observers_run() {
    for typed in [true, false] {
        let responses = Arc::new(AtomicUsize::new(0));
        let called = Arc::clone(&responses);
        let dispatcher = EventDispatcher::new("verify", "");
        let dispatcher = if typed {
            dispatcher.on_card_action_trigger(move |action| {
                called.fetch_add(1, Ordering::SeqCst);
                async move {
                    assert_eq!(action.event_id.as_deref(), Some("ev"));
                    Ok(CardActionTriggerResponse::acknowledge().toast(Toast::new("explicit")?))
                }
            })
        } else {
            dispatcher.on_callback(CARD, move |value| {
                called.fetch_add(1, Ordering::SeqCst);
                async move {
                    assert_eq!(value.as_value()["action"]["tag"], "button");
                    JsonValue::from_serializable(
                        json!({"toast":{"type":"info","content":"explicit"}}),
                    )
                }
            })
        };
        let observations = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&observations);
        let channel = Channel::builder(&sdk(), dispatcher)
            .on_card_action(move |action| {
                seen.fetch_add(1, Ordering::SeqCst);
                async move {
                    let request = action.as_request();
                    assert_eq!(request.app_tenant_key.as_deref(), Some("receiver"));
                    assert_eq!(request.event_id.as_deref(), Some("ev"));
                    Ok(())
                }
            })
            .build()
            .unwrap();
        let result = channel.dispatcher().handle(action()).await;
        assert_eq!(result.status_code, 200);
        assert_eq!(
            serde_json::from_slice::<Value>(&result.body).unwrap(),
            json!({"toast":{"type":"info","content":"explicit"}})
        );
        assert_eq!(responses.load(Ordering::SeqCst), 1);
        assert_eq!(observations.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test(start_paused = true)]
async fn card_observers_share_the_deadline_and_can_prevent_the_reply() {
    let calls = Arc::new(AtomicUsize::new(0));
    let invoked = Arc::clone(&calls);
    let dispatcher = EventDispatcher::new("verify", "").on_card_action_trigger(move |_| {
        invoked.fetch_add(1, Ordering::SeqCst);
        async {
            tokio::time::sleep(Duration::from_secs(2)).await;
            Ok(CardActionTriggerResponse::acknowledge().toast(Toast::new("too late")?))
        }
    });
    let observations = AtomicUsize::new(0);
    let channel = Channel::builder(&sdk(), dispatcher)
        .on_card_action(move |_| {
            let fail = observations.fetch_add(1, Ordering::SeqCst) == 0;
            async move {
                if fail {
                    return Err(EventError::Handler.into());
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
                Ok(())
            }
        })
        .build()
        .unwrap();
    let dispatcher = channel.dispatcher();
    for (index, failure) in [EventError::Handler, EventError::CardCallbackTimeout]
        .into_iter()
        .enumerate()
    {
        let result = dispatcher.handle(action()).await;
        assert_eq!(result.status_code, 500);
        let expected = LarkError::from(failure).to_string();
        assert_eq!(
            serde_json::from_slice::<Value>(&result.body).unwrap(),
            json!({"msg":expected})
        );
        assert_eq!(calls.load(Ordering::SeqCst), index);
    }
}

#[tokio::test]
async fn envelope_tenant_scopes_messages_even_if_the_actor_and_message_id_are_identical() {
    let (addr, calls, server) = counting_json_server(r#"{"code":1}"#).await;
    let received = Arc::new(Mutex::new(Vec::new()));
    let direct = Arc::clone(&received);
    let observed = Arc::clone(&received);
    let rejected = Arc::new(Mutex::new(Vec::new()));
    let rejection = Arc::clone(&rejected);
    let channel = Channel::builder(&client_for(addr), EventDispatcher::new("verify", ""))
        .bot_identity("first", bot("ou_bot"))
        .bot_identity("second", bot("ou_second"))
        .on_message(move |item| {
            direct.lock().unwrap().push(item);
            async { Ok(()) }
        })
        .on_event(move |event| {
            if let ChannelEvent::Message(item) = event {
                observed.lock().unwrap().push(item);
            }
            async { Ok(()) }
        })
        .on_rejected(move |reject| {
            rejection.lock().unwrap().push(reject);
            async { Ok(()) }
        })
        .build()
        .unwrap();
    let dispatcher = channel.dispatcher();
    for tenant in ["first", "second", "first", "second"] {
        let mut event = mentioned_group_event("om_shared");
        event.sender.tenant_key = "external".into();
        event.sender.is_agent = Some(false);
        event.message.mentions[0].is_agent = Some(false);
        if tenant == "second" {
            event.message.mentions[0].id =
                Some(serde_json::from_value(json!({"open_id":"ou_second"})).unwrap());
        }
        let response = dispatcher.handle(message(tenant, event)).await;
        assert_eq!(response.status_code, 200);
        assert_eq!(response.body, br#"{"msg":"success"}"#);
    }
    let mut invalid = message("first", dm_message_event("conflict"));
    let mut body: Value = serde_json::from_slice(&invalid.body).unwrap();
    body["header"]["app_id"] = json!("different");
    invalid.body = serde_json::to_vec(&body).unwrap();
    assert_eq!(dispatcher.handle(invalid).await.status_code, 500);
    for tenant in ["", "   "] {
        let result = dispatcher
            .handle(message(tenant, dm_message_event("missing")))
            .await;
        assert_eq!(result.status_code, 500);
        assert_eq!(
            serde_json::from_slice::<Value>(&result.body).unwrap()["msg"],
            LarkError::from(EventError::ChannelTenant).to_string()
        );
    }
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    let rejected = rejected.lock().unwrap();
    assert_eq!(rejected.len(), 2);
    for (rejection, tenant) in rejected.iter().zip(["first", "second"]) {
        assert_eq!(rejection.reason, RejectReason::Duplicate);
        assert_eq!(rejection.context.as_ref().unwrap().tenant_key, tenant);
        assert_eq!(rejection.event_key.as_ref().unwrap().as_str(), "om_shared");
    }
    let items = received.lock().unwrap();
    assert_eq!(items.len(), 4);
    for (pair, tenant) in items.as_chunks::<2>().0.iter().zip(["first", "second"]) {
        assert!(Arc::ptr_eq(&pair[0], &pair[1]));
        let ctx = pair[0].context.as_ref().unwrap();
        assert_eq!(ctx.tenant_key, tenant);
        assert_eq!(ctx.app_id.as_str(), "app_id");
        assert_eq!(ctx.event_id.as_deref(), Some("ev"));
        assert_eq!(pair[0].sender.tenant_key, "external");
        assert_eq!(pair[0].sender.is_agent, Some(false));
        assert_eq!(pair[0].mentions[0].is_agent, Some(false));
        assert!(pair[0].mentions[0].is_bot);
    }
    server.abort();
}

#[test]
fn manual_policy_separates_self_other_apps_agents_and_people() {
    let channel = Channel::builder(&sdk(), EventDispatcher::new("", ""))
        .bot_identity("receiver", bot("ou_self"))
        .build()
        .unwrap();
    let accept = |event| channel.accept_message("receiver", event);
    let mut app = dm_message_event("app");
    app.sender.sender_type = "app".into();
    let mut agent = dm_message_event("agent");
    agent.sender.is_agent = Some(true);
    for (event, reason) in [
        (app, RejectReason::BotSender),
        (agent, RejectReason::AgentSender),
    ] {
        let ChannelDecision::Rejected(reject) = accept(event.clone()) else {
            panic!("unexpected admission")
        };
        assert_eq!(reject.reason, reason);
        assert!(matches!(
            accept(event),
            ChannelDecision::Rejected(RejectEvent {
                reason: RejectReason::Duplicate,
                ..
            })
        ));
    }
    channel.update_policy(
        ChannelPolicy::default()
            .allow_agent_senders(true)
            .allow_bot_senders(true),
    );
    let mut own = dm_message_event("self");
    own.sender.sender_id = Some(serde_json::from_value(json!({"open_id":"ou_self"})).unwrap());
    assert!(matches!(
        accept(own),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::SelfSender,
            ..
        })
    ));
    let mut other = dm_message_event("other");
    other.sender.sender_type = "app".into();
    assert!(matches!(accept(other), ChannelDecision::Accepted(_)));
    let mut agent = dm_message_event("allowed-agent");
    agent.sender.is_agent = Some(true);
    assert!(matches!(accept(agent), ChannelDecision::Accepted(_)));
    assert!(matches!(
        channel.accept_message("", dm_message_event("x")),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::MissingTenant,
            ..
        })
    ));
    assert!(matches!(
        channel.accept_message("unknown", dm_message_event("x")),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::IdentityUnavailable,
            ..
        })
    ));
    channel
        .remember_bot_identity("unknown", bot("ou_other"))
        .unwrap();
    assert!(matches!(
        channel.accept_message("unknown", dm_message_event("x")),
        ChannelDecision::Accepted(_)
    ));
}

#[test]
fn only_matching_visible_placeholders_support_structured_mentions() {
    let channel = Channel::builder(&sdk(), EventDispatcher::new("", ""))
        .bot_identity("tenant", bot("ou_bot"))
        .policy(
            ChannelPolicy::default()
                .respond_to_mention_all(true)
                .reject_duplicates(false),
        )
        .build()
        .unwrap();
    let accepted = |event| {
        matches!(
            channel.accept_message("tenant", event),
            ChannelDecision::Accepted(_)
        )
    };
    for text in [
        "@all",
        "@_user_11",
        "@_user_1suffix",
        "`@_user_1`",
        "~~~\n@_user_1\n~~~",
        "\\@_user_1",
        "@_all",
    ] {
        let mut event = mentioned_group_event("placeholder");
        event.message.mentions[0].name = "@all".into();
        event.message.content = json!({"text":text}).to_string().into();
        assert!(!accepted(event), "{text}");
    }
    let mut wrong_id = mentioned_group_event("different-type");
    wrong_id.message.mentions[0].id =
        Some(serde_json::from_value(json!({"user_id":"ou_bot"})).unwrap());
    assert!(!accepted(wrong_id));
    let mut ambiguous = mentioned_group_event("ambiguous");
    let mut other = ambiguous.message.mentions[0].clone();
    other.id = Some(serde_json::from_value(json!({"open_id":"ou_other"})).unwrap());
    ambiguous.message.mentions.push(other);
    assert!(!accepted(ambiguous));
    let mut repeated = mentioned_group_event("repeat");
    repeated.message.content = json!({"text":"@_user_1 and @_user_1"}).to_string().into();
    assert!(accepted(repeated));
    assert!(accepted(mentioned_group_event("matched")));
    for (markdown, admit) in [
        (r#"<at user_id="ou_bot"></at>"#, true),
        (r#"<at user_id="bot_user"></at>"#, false),
        (r#"<at user_id="ou_other">ou_bot</at>"#, false),
        (r#"`<at user_id="ou_bot"></at>`"#, false),
        ("ou_bot", false),
    ] {
        let mut event = mentioned_group_event("rich-text");
        event.message.message_type = "post".into();
        event.message.content = json!({
            "content":[[{"tag":"at","user_id":"@_user_1"}]],
            "content_v2":[[{"tag":"md","text":markdown}]]
        })
        .to_string()
        .into();
        assert_eq!(accepted(event), admit, "{markdown}");
    }
    for (text, admit) in [("@all", false), ("`@_all`", false), ("notify @_all", true)] {
        let mut event = mentioned_group_event("everyone");
        event.message.mentions[0].key = "@_all".to_owned();
        event.message.mentions[0].mentioned_type = "all".to_owned();
        event.message.content = json!({"text":text}).to_string().into();
        assert_eq!(accepted(event), admit);
    }
}

#[tokio::test]
async fn failed_lookup_does_not_open_admission_or_consume_the_message_id() {
    let (addr, calls, server) = counting_json_server(r#"{"code":777,"msg":"private-id"}"#).await;
    let rejects = Arc::new(Mutex::new(Vec::new()));
    let capture = Arc::clone(&rejects);
    let accepted = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&accepted);
    let channel = Channel::builder(&client_for(addr), EventDispatcher::new("verify", ""))
        .on_rejected(move |event| {
            capture.lock().unwrap().push(event.reason.clone());
            async { Ok(()) }
        })
        .on_message(move |_| {
            count.fetch_add(1, Ordering::SeqCst);
            async { Ok(()) }
        })
        .build()
        .unwrap();
    let dispatcher = channel.dispatcher();
    for _ in 0..2 {
        let response = dispatcher
            .handle(message("tenant", dm_message_event("retry")))
            .await;
        assert_eq!(response.status_code, 500);
        assert_eq!(
            serde_json::from_slice::<Value>(&response.body).unwrap()["msg"],
            LarkError::from(EventError::BotIdentityUnavailable).to_string()
        );
    }
    let error = channel
        .get_bot_identity(&identity_option("tenant"))
        .await
        .unwrap_err();
    assert_eq!(error.api_code(), Some(777));
    assert!(!format!("{error:?} {error}").contains("private"));
    assert_eq!(
        *rejects.lock().unwrap(),
        [
            RejectReason::IdentityUnavailable,
            RejectReason::IdentityUnavailable
        ]
    );
    assert_eq!(accepted.load(Ordering::SeqCst), 0);
    channel
        .remember_bot_identity("tenant", bot("ou_bot"))
        .unwrap();
    assert_eq!(
        dispatcher
            .handle(message("tenant", dm_message_event("retry")))
            .await
            .status_code,
        200
    );
    assert_eq!(accepted.load(Ordering::SeqCst), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    server.abort();
}

#[tokio::test]
async fn bot_cache_rejects_mismatched_apps_missing_tenants_and_empty_identities() {
    let (addr, server, requests) = mock_json_server_with_requests(vec![
        r#"{"code":0,"bot":{"app_id":"private-app","open_id":"private-user"}}"#,
        r#"{"code":0,"bot":{"app_id":"app_id"}}"#,
    ])
    .await;
    let channel = Channel::builder(&client_for(addr), EventDispatcher::new("", ""))
        .bot_identity("known", bot("ou_bot"))
        .build()
        .unwrap();
    let mismatch = BotIdentity {
        app_id: Some("another".parse().unwrap()),
        ..bot("ou_wrong")
    };
    assert_eq!(
        channel.remember_bot_identity("known", mismatch),
        Err(EventError::ChannelApp.into())
    );
    assert!(
        channel
            .remember_bot_identity("empty", BotIdentity::default())
            .is_err()
    );
    assert_eq!(
        channel
            .get_bot_identity(&identity_option("known"))
            .await
            .unwrap(),
        bot("ou_bot")
    );
    for option in [RequestOption::default(), identity_option("  ")] {
        assert_eq!(
            channel.get_bot_identity(&option).await,
            Err(EventError::ChannelTenant.into())
        );
    }
    assert!(requests.lock().unwrap().is_empty());
    let error = channel
        .get_bot_identity(&identity_option("first"))
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        LarkError::InvalidResponseField {
            field: "bot.app_id",
            ..
        }
    ));
    assert!(!format!("{error:?} {error}").contains("private-"));
    assert!(matches!(
        channel.get_bot_identity(&identity_option("second")).await,
        Err(LarkError::MissingResponseField {
            field: "bot.open_id",
            ..
        })
    ));
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn expiry_and_failed_refresh_allow_only_the_configured_stale_window() {
    for fallback in [Duration::ZERO, Duration::from_secs(8)] {
        let (addr, server, requests) = mock_json_server_with_requests(vec![
            r#"{"code":0,"bot":{"open_id":"ou_initial"}}"#,
            r#"{"code":711,"msg":"private"}"#,
            r#"{"code":0,"bot":{"open_id":"ou_recovered"}}"#,
        ])
        .await;
        let channel = Channel::builder(&client_for(addr), EventDispatcher::new("", ""))
            .bot_identity_cache(BotIdentityCacheConfig {
                ttl: Duration::from_secs(60),
                min_refresh_interval: Duration::from_secs(30),
                max_stale: fallback,
                ..Default::default()
            })
            .build()
            .unwrap();
        let option = identity_option("tenant");
        assert_eq!(
            channel.get_bot_identity(&option).await.unwrap(),
            bot("ou_initial")
        );
        pause();
        advance(Duration::from_secs(60)).await;
        resume();
        let (first, second) = tokio::join!(
            channel.get_bot_identity(&option),
            channel.get_bot_identity(&option)
        );
        assert_eq!(first, second);
        if fallback.is_zero() {
            assert_eq!(first.unwrap_err().api_code(), Some(711));
        } else {
            assert_eq!(first.unwrap(), bot("ou_initial"));
        }
        assert_eq!(requests.lock().unwrap().len(), 2);
        pause();
        advance(Duration::from_secs(9)).await;
        resume();
        assert_eq!(
            channel
                .get_bot_identity(&option)
                .await
                .unwrap_err()
                .api_code(),
            Some(711)
        );
        assert_eq!(requests.lock().unwrap().len(), 2);
        pause();
        advance(Duration::from_secs(21)).await;
        resume();
        assert_eq!(
            channel.get_bot_identity(&option).await.unwrap(),
            bot("ou_recovered")
        );
        assert_eq!(requests.lock().unwrap().len(), 3);
        server.abort();
    }
}

#[tokio::test]
async fn bounded_cache_evicts_lookup_entries_and_never_replaces_pinned_identities() {
    let (addr, server, requests) = mock_json_server_with_requests(vec![
        r#"{"code":0,"bot":{"open_id":"ou_first"}}"#,
        r#"{"code":0,"bot":{"open_id":"ou_second"}}"#,
        r#"{"code":0,"bot":{"open_id":"ou_reloaded"}}"#,
    ])
    .await;
    let channel = Channel::builder(&client_for(addr), EventDispatcher::new("", ""))
        .bot_identity_cache(BotIdentityCacheConfig {
            capacity: 2,
            ..Default::default()
        })
        .bot_identity("pinned", bot("ou_pinned"))
        .build()
        .unwrap();
    for (tenant, expected) in [
        ("first", "ou_first"),
        ("second", "ou_second"),
        ("pinned", "ou_pinned"),
        ("first", "ou_reloaded"),
    ] {
        assert_eq!(
            channel
                .get_bot_identity(&identity_option(tenant))
                .await
                .unwrap(),
            bot(expected)
        );
    }
    channel
        .remember_bot_identity("first", bot("ou_fixed"))
        .unwrap();
    assert_eq!(
        channel.get_bot_identity(&identity_option("third")).await,
        Err(EventError::BotIdentityCapacity.into())
    );
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn unrelated_tenants_refresh_in_parallel_and_pins_win_against_in_flight_lookups() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = client_for(listener.local_addr().unwrap());
    let channel = Arc::new(
        Channel::builder(&client, EventDispatcher::new("", ""))
            .bot_identity_cache(BotIdentityCacheConfig {
                capacity: 2,
                ..Default::default()
            })
            .build()
            .unwrap(),
    );
    let lookup = |tenant: &'static str| {
        let channel = Arc::clone(&channel);
        tokio::spawn(async move { channel.get_bot_identity(&identity_option(tenant)).await })
    };
    timeout(Duration::from_secs(4), async {
        let first = lookup("first");
        let (mut one, _) = listener.accept().await.unwrap();
        assert!(
            read_request(&mut one)
                .await
                .unwrap()
                .starts_with("GET /open-apis/bot/v3/info")
        );
        let second = lookup("second");
        let (mut two, _) = listener.accept().await.unwrap();
        assert!(
            read_request(&mut two)
                .await
                .unwrap()
                .starts_with("GET /open-apis/bot/v3/info")
        );
        assert_eq!(
            channel.get_bot_identity(&identity_option("third")).await,
            Err(EventError::BotIdentityCapacity.into())
        );
        channel
            .remember_bot_identity("first", bot("ou_pinned"))
            .unwrap();
        let body = r#"{"code":0,"bot":{"open_id":"ou_fetched"}}"#;
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        one.write_all(reply.as_bytes()).await.unwrap();
        two.write_all(reply.as_bytes()).await.unwrap();
        assert_eq!(first.await.unwrap().unwrap(), bot("ou_pinned"));
        assert_eq!(second.await.unwrap().unwrap(), bot("ou_fetched"));
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn reaction_and_membership_observers_share_the_complete_app_context() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let reaction = Arc::clone(&seen);
    let membership = Arc::clone(&seen);
    let all = Arc::clone(&seen);
    let channel = Channel::builder(&sdk(), EventDispatcher::new("verify", ""))
        .on_reaction(move |item| {
            reaction.lock().unwrap().push(ChannelEvent::Reaction(item));
            async { Ok(()) }
        })
        .on_bot_membership(move |item| {
            membership
                .lock()
                .unwrap()
                .push(ChannelEvent::BotMembership(item));
            async { Ok(()) }
        })
        .on_event(move |item| {
            all.lock().unwrap().push(item);
            async { Ok(()) }
        })
        .build()
        .unwrap();
    let dispatcher = channel.dispatcher();
    for key in [
        "im.message.reaction.created_v1",
        "im.message.reaction.deleted_v1",
        "im.chat.member.bot.added_v1",
        "im.chat.member.bot.deleted_v1",
    ] {
        let event = json!({"operator_tenant_key":"external","i18n_names":{"en_us":"Group"},"message_id":"om_reacted",
            "reaction_type":{"emoji_type":"THANKS"},"app_id":"actor","chat_id":"oc_group"});
        assert_eq!(
            dispatcher
                .handle(request(key, "receiver", event))
                .await
                .status_code,
            200
        );
    }
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 8);
    for pair in seen.as_chunks::<2>().0 {
        match (&pair[0], &pair[1]) {
            (ChannelEvent::Reaction(a), ChannelEvent::Reaction(b)) => {
                assert!(Arc::ptr_eq(a, b));
                assert_eq!(a.context.tenant_key, "receiver");
                assert_eq!(a.emoji_type.as_deref(), Some("THANKS"));
                assert_eq!(a.context.event_id.as_deref(), Some("ev"));
            }
            (ChannelEvent::BotMembership(a), ChannelEvent::BotMembership(b)) => {
                assert!(Arc::ptr_eq(a, b));
                assert_eq!(a.context.tenant_key, "receiver");
                assert_eq!(a.operator_tenant_key, "external");
                assert_eq!(
                    a.i18n_names.as_ref().unwrap().en_us.as_deref(),
                    Some("Group")
                );
            }
            _ => panic!("unexpected event pair"),
        }
    }
}

#[test]
fn tenant_user_ids_do_not_authenticate_external_actors_or_mentions() {
    let identity = BotIdentity {
        user_id: Some("bot_user".parse().unwrap()),
        ..Default::default()
    };
    let channel = Channel::builder(&sdk(), EventDispatcher::new("", ""))
        .bot_identity("tenant", identity)
        .policy(
            ChannelPolicy::default()
                .allow_sender("tenant", PersonId::UserId("user_1".parse().unwrap())),
        )
        .build()
        .unwrap();
    for tenant in ["external", ""] {
        let mut event = dm_message_event(if tenant.is_empty() {
            "missing"
        } else {
            "external"
        });
        event.sender.tenant_key = tenant.into();
        let ChannelDecision::Rejected(rejection) = channel.accept_message("tenant", event) else {
            panic!("tenant-local ID crossed a tenant boundary")
        };
        assert!(matches!(rejection.reason, RejectReason::SenderNotAllowed));
    }
    let mut event = mentioned_group_event("external-bot");
    event.message.mentions[0].tenant_key = "other".into();
    assert!(matches!(
        channel.accept_message("tenant", event),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::NoMention,
            ..
        })
    ));
    assert!(matches!(
        channel.accept_message("tenant", mentioned_group_event("same")),
        ChannelDecision::Accepted(_)
    ));
}

#[tokio::test]
async fn webhook_verifies_before_admission_and_fails_closed_on_observer_error_or_unwind() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&attempts);
    let channel = Channel::builder(&sdk(), EventDispatcher::new("verify", ""))
        .bot_identity("tenant", bot("ou_bot"))
        .on_event(move |event| {
            let count = Arc::clone(&count);
            async move {
                if let ChannelEvent::Message(_) = event {
                    match count.fetch_add(1, Ordering::SeqCst) {
                        0 => return Err(EventError::Handler.into()),
                        1 => panic!("private-observer-panic"),
                        _ => {}
                    }
                }
                Ok(())
            }
        })
        .build()
        .unwrap();
    let dispatcher = channel.dispatcher();
    let mut wrong_token = message("tenant", dm_message_event("om_same"));
    let mut body: Value = serde_json::from_slice(&wrong_token.body).unwrap();
    body["header"]["token"] = json!("private-token");
    wrong_token.body = serde_json::to_vec(&body).unwrap();
    assert_eq!(dispatcher.handle(wrong_token).await.status_code, 500);
    assert_eq!(attempts.load(Ordering::SeqCst), 0);
    for (code, msg) in [
        (500, "event error: event handler failed"),
        (500, "Server Internal Error"),
        (200, "success"),
        (200, "success"),
    ] {
        let response = dispatcher
            .handle(message("tenant", dm_message_event("om_same")))
            .await;
        assert_eq!(response.status_code, code);
        assert_eq!(
            serde_json::from_slice::<Value>(&response.body).unwrap(),
            json!({"msg":msg})
        );
    }
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
}

#[test]
fn unknown_chat_types_do_not_bypass_group_admission() {
    let channel = Channel::builder(&sdk(), EventDispatcher::new("", ""))
        .bot_identity("tenant", bot("ou_bot"))
        .build()
        .unwrap();
    for kind in ["", "unknown", "group "] {
        let mut event = dm_message_event(&format!("om_{}", kind.len()));
        event.message.chat_type = kind.to_owned();
        assert!(matches!(
            channel.accept_message("tenant", event),
            ChannelDecision::Rejected(RejectEvent {
                reason: RejectReason::UnknownChatType,
                ..
            })
        ));
    }
}

#[test]
fn replies_to_a_common_reference_preserve_each_actor_and_topic() {
    let channel = Channel::builder(&sdk(), EventDispatcher::new("", ""))
        .bot_identity("tenant", bot("ou_bot"))
        .build()
        .unwrap();
    let reply = |actor: &str, id: &str, thread: &str, agent: Option<bool>| {
        let mut event = mentioned_group_event(id);
        event.sender.sender_id = Some(serde_json::from_value(json!({"open_id":actor})).unwrap());
        event.sender.is_agent = agent;
        event.message.mentions[0].is_agent = agent;
        event.message.thread_id = serde_json::from_value(json!(thread)).unwrap();
        event.message.parent_id = serde_json::from_value(json!("om_notice")).unwrap();
        event.message.root_id = serde_json::from_value(json!("om_root")).unwrap();
        event.message.sync_to_chat_info = Some(
            serde_json::from_value(json!({
                "type": 777, "thread_id": thread, "related_message_id": format!("sync_{id}"),
            }))
            .unwrap(),
        );
        let decoded = event.message.decode().unwrap();
        let bare = NormalizedMessage::from_event(event.clone()).unwrap();
        assert!(bare.context.is_none());
        let ChannelDecision::Accepted(delivered) = channel.accept_message("tenant", event.clone())
        else {
            panic!("valid topic reply was rejected");
        };
        assert_eq!(delivered.sender.is_agent, agent);
        assert_eq!(delivered.mentions[0].is_agent, agent);
        assert_eq!(delivered.sender.user_id, event.sender.sender_id);
        assert_eq!(delivered.content.as_str(), event.message.content.as_str());
        assert_eq!(delivered.message_id, *decoded.message_id());
        let ids = decoded.identifiers();
        assert_eq!(delivered.thread_id.as_ref(), ids.thread_id());
        assert_eq!(delivered.root_id.as_ref(), ids.root_id());
        assert_eq!(delivered.parent_id.as_ref(), ids.parent_id());
        assert_eq!(delivered.chat_id.as_ref(), ids.chat_id());
        let link = delivered.sync_to_chat_info.as_ref().unwrap();
        assert_eq!(link.type_, Some(777));
        assert_eq!(link.thread_id.valid(), ids.sync_thread_id());
        assert_eq!(link.related_message_id.valid(), ids.related_message_id());
        assert_eq!(
            delivered
                .decode_content(&Default::default())
                .unwrap()
                .parts(),
            decoded.content().parts()
        );
        delivered
    };
    let first = reply("ou_first", "om_first", "omt_first", Some(false));
    let second = reply("ou_second", "om_second", "omt_second", None);
    assert_eq!(first.parent_id, second.parent_id);
    assert_ne!(first.sender.user_id, second.sender.user_id);
    assert_ne!(first.thread_id, second.thread_id);
    assert_ne!(first.message_id, second.message_id);
}

#[tokio::test]
async fn policy_rejection_is_final_even_if_the_rejection_observer_fails() {
    let reasons = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&reasons);
    let channel = Channel::builder(&sdk(), EventDispatcher::new("verify", ""))
        .bot_identity("tenant", bot("ou_bot"))
        .on_rejected(move |rejection| {
            seen.lock().unwrap().push(rejection.reason.clone());
            async move {
                if rejection.reason == RejectReason::NoMention {
                    return Err(EventError::Handler.into());
                }
                Ok(())
            }
        })
        .build()
        .unwrap();
    let dispatcher = channel.dispatcher();
    let mut event = mentioned_group_event("om_denied");
    event.message.mentions.clear();
    assert_eq!(
        dispatcher
            .handle(message("tenant", event.clone()))
            .await
            .status_code,
        500
    );
    channel.update_policy(ChannelPolicy::default().require_mention(false));
    assert_eq!(
        dispatcher
            .handle(message("tenant", event))
            .await
            .status_code,
        200
    );
    assert_eq!(
        *reasons.lock().unwrap(),
        [RejectReason::NoMention, RejectReason::Duplicate]
    );
}

fn action_from(app_id: Option<&str>) -> EventReq {
    let mut req = action();
    let mut body: Value = serde_json::from_slice(&req.body).unwrap();
    if let Some(id) = app_id {
        body["header"]["app_id"] = json!(id);
    } else {
        body["header"].as_object_mut().unwrap().remove("app_id");
    }
    req.body = serde_json::to_vec(&body).unwrap();
    req
}

#[tokio::test]
async fn channel_checks_the_app_before_card_observers_and_either_responder() {
    for (explicit, observe) in [(false, true), (true, true), (true, false)] {
        let replies = Arc::new(AtomicUsize::new(0));
        let observations = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&observations);
        let seen = Arc::clone(&replies);
        let mut dispatcher = EventDispatcher::new("verify", "");
        if explicit {
            dispatcher = dispatcher.on_card_action_trigger(move |_| {
                seen.fetch_add(1, Ordering::SeqCst);
                async { Ok(CardActionTriggerResponse::acknowledge()) }
            });
        }
        let client = sdk();
        let mut builder = Channel::builder(&client, dispatcher);
        if observe {
            builder = builder.on_card_action(move |_| {
                count.fetch_add(1, Ordering::SeqCst);
                async { Ok(()) }
            });
        }
        if !explicit {
            let seen = Arc::clone(&replies);
            builder = builder.respond_to_card_action(move |_| {
                seen.fetch_add(1, Ordering::SeqCst);
                async { Ok(CardActionTriggerResponse::acknowledge()) }
            });
        }
        let dispatcher = builder.build().unwrap().dispatcher();
        let response = dispatcher.handle(action_from(Some("different-app"))).await;
        assert_eq!(response.status_code, 500);
        assert_eq!(
            serde_json::from_slice::<Value>(&response.body).unwrap(),
            json!({"msg":LarkError::from(EventError::ChannelApp).to_string()})
        );
        assert_eq!(observations.load(Ordering::SeqCst), 0);
        assert_eq!(replies.load(Ordering::SeqCst), 0);
        for app in [None, Some("app_id")] {
            assert_eq!(dispatcher.handle(action_from(app)).await.status_code, 200);
        }
        assert_eq!(
            observations.load(Ordering::SeqCst),
            if observe { 2 } else { 0 }
        );
        assert_eq!(replies.load(Ordering::SeqCst), 2);
    }
    let ordinary = EventDispatcher::new("verify", "").on_card_action_trigger(|_| async {
        Ok(CardActionTriggerResponse::acknowledge().toast(Toast::new("ordinary")?))
    });
    let response = ordinary.handle(action_from(Some("different-app"))).await;
    assert_eq!(response.status_code, 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&response.body).unwrap()["toast"]["content"],
        "ordinary"
    );
}

#[tokio::test]
async fn unobserved_raw_card_responder_checks_app_without_decoding_the_action() {
    let replies = Arc::new(AtomicUsize::new(0));
    let called = Arc::clone(&replies);
    let dispatcher = EventDispatcher::new("verify", "").on_callback(CARD, move |value| {
        called.fetch_add(1, Ordering::SeqCst);
        async move { Ok(value) }
    });
    let dispatcher = Channel::builder(&sdk(), dispatcher)
        .build()
        .unwrap()
        .dispatcher();
    let response = dispatcher.handle(action_from(Some("different-app"))).await;
    assert_eq!(response.status_code, 500);
    assert_eq!(replies.load(Ordering::SeqCst), 0);
    let raw = json!({"action":"custom"});
    let response = dispatcher
        .handle(request(CARD, "receiver", raw.clone()))
        .await;
    assert_eq!(response.status_code, 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&response.body).unwrap(),
        raw
    );
    assert_eq!(replies.load(Ordering::SeqCst), 1);
}

#[test]
fn identical_local_ids_must_be_listed_in_each_receiving_tenant() {
    let local = PersonId::UserId("user_1".parse().unwrap());
    for policy in [
        ChannelPolicy::default().allow_sender("north", local.clone()),
        ChannelPolicy::default()
            .dm_mode(DmMode::Allowlist)
            .allow_dm_sender("north", local.clone()),
    ] {
        let channel = Channel::builder(&sdk(), EventDispatcher::new("", ""))
            .bot_identity("north", bot("ou_north"))
            .bot_identity("south", bot("ou_south"))
            .policy(policy)
            .build()
            .unwrap();
        for tenant in ["north", "south"] {
            let mut event = dm_message_event("om_shared");
            event.sender.tenant_key = tenant.into();
            match channel.accept_message(tenant, event) {
                ChannelDecision::Accepted(_) => assert_eq!(tenant, "north"),
                ChannelDecision::Rejected(rejection) => {
                    assert_eq!(tenant, "south");
                    assert_eq!(rejection.reason, RejectReason::SenderNotAllowed);
                }
            }
        }
    }
    let channel = Channel::builder(&sdk(), EventDispatcher::new("", ""))
        .bot_identity("north", bot("ou_north"))
        .bot_identity("south", bot("ou_south"))
        .policy(
            ChannelPolicy::default()
                .allow_sender("north", PersonId::OpenId("ou_user".parse().unwrap())),
        )
        .build()
        .unwrap();
    let mut external = dm_message_event("om_external");
    external.sender.tenant_key = "external".into();
    assert!(matches!(
        channel.accept_message("north", external.clone()),
        ChannelDecision::Accepted(_)
    ));
    assert!(matches!(
        channel.accept_message("south", external),
        ChannelDecision::Rejected(RejectEvent {
            reason: RejectReason::SenderNotAllowed,
            ..
        })
    ));
}

#[test]
fn sender_and_time_checks_do_not_classify_unknown_data_as_an_active_user() {
    let channel = Channel::builder(&sdk(), EventDispatcher::new("", ""))
        .bot_identity("tenant", bot("ou_bot"))
        .policy(ChannelPolicy::default().reject_duplicates(false))
        .build()
        .unwrap();
    let reject = |event| {
        let ChannelDecision::Rejected(rejection) = channel.accept_message("tenant", event) else {
            panic!("unknown sender or invalid timestamp was accepted")
        };
        rejection.reason
    };
    for kind in ["", "unknown", "Bot"] {
        let mut event = dm_message_event("om_sender");
        event.sender.sender_type = kind.into();
        assert_eq!(reject(event), RejectReason::UnknownSenderType);
    }
    for value in ["", "invalid", "-1", "18446744073709551616"] {
        let mut event = dm_message_event("om_time");
        event.message.create_time = value.into();
        assert_eq!(reject(event), RejectReason::InvalidCreateTime);
    }
    let mut event = dm_message_event("om_expired");
    event.message.create_time = "0".into();
    assert_eq!(reject(event), RejectReason::Stale);
    channel.update_policy(ChannelPolicy::default().max_event_age(None));
    let mut event = dm_message_event("om_time");
    event.message.create_time.clear();
    assert!(matches!(
        channel.accept_message("tenant", event),
        ChannelDecision::Accepted(_)
    ));
}
