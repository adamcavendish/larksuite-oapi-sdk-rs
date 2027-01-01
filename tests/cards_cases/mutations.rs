use std::time::Duration;

use larksuite_oapi_sdk_rs::card::cardkit::{
    CardBatchAction, CardDocument, CardElement, CardKitUpdateSession, CardSettings, CardTemplate,
    ElementInsertion, ElementInsertionPosition, IdempotencyKey, PartialCardElement,
    TemplateVariables, UpdateSequence,
};
use larksuite_oapi_sdk_rs::card::v2::{Body, Card, Config, Element, Markdown};
use larksuite_oapi_sdk_rs::id::{ElementId, TemplateId};
use larksuite_oapi_sdk_rs::service::cardkit::{
    BatchUpdateCardReqBody, CardContent, ContentCardElementReqBody, CreateCardElementReqBody,
    SettingsCardReqBody, UpdateCardReqBody,
};
use larksuite_oapi_sdk_rs::{JsonValue, LarkClient, SubmissionState};
use serde_json::{Value, json};

use crate::common::{self, http_response, mock_server_with_requests};

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("test_app_id", "test_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

fn request_body(request: &str) -> serde_json::Value {
    serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap()
}

#[tokio::test]
async fn cardkit_session_orders_all_mutations_and_advances_once_per_batch() {
    let empty = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _handle, requests) =
        mock_server_with_requests(vec![http_response(200, empty); 8]).await;
    let client = client_for(addr);
    let option = common::tenant_option();
    let mut session = CardKitUpdateSession::new("card-1".parse().unwrap());
    let target: ElementId = "stream_content".parse().unwrap();
    let settings = CardSettings::new().config(Config::new().update_multi());
    let element = CardElement::new(Element::Markdown(
        Markdown::new("Preparing").element_id("stream_content"),
    ));
    let insertion =
        ElementInsertion::new(ElementInsertionPosition::Append, [element.clone()]).unwrap();
    let patch = PartialCardElement::new(serde_json::json!({"content": "Updated"}).into()).unwrap();

    session
        .prepare_settings(&settings, key("settings"))
        .unwrap();
    session.submit(&client, &option).await.unwrap();
    session.prepare_insert(&insertion, key("insert")).unwrap();
    session.submit(&client, &option).await.unwrap();
    session
        .prepare_element(&target, &element, key("replace"))
        .unwrap();
    session.submit(&client, &option).await.unwrap();
    session
        .prepare_patch(&target, &patch, key("patch"))
        .unwrap();
    session.submit(&client, &option).await.unwrap();
    session
        .prepare_content(&target, "Updated text", key("text"))
        .unwrap();
    session.submit(&client, &option).await.unwrap();
    let document = CardDocument::new(Card::new().config(Config::new().update_multi()).body(
        Body::new().element(Element::Markdown(
            Markdown::new("Replaced").element_id("stream_content"),
        )),
    ))
    .unwrap();
    session
        .prepare_document(&document, key("document"))
        .unwrap();
    let mut corrupted = serde_json::to_value(&session).unwrap();
    corrupted["position"]["value"]["body"]["card"]["data"] = json!(r#"{"schema":"2.0"}"#);
    assert!(serde_json::from_value::<CardKitUpdateSession>(corrupted).is_err());
    assert!(restored(&session).is_unconfirmed());
    session.submit(&client, &option).await.unwrap();
    session.prepare_delete(&target, key("delete")).unwrap();
    session.submit(&client, &option).await.unwrap();
    session
        .prepare_batch(
            [
                CardBatchAction::update_settings(settings.clone()).unwrap(),
                CardBatchAction::add_elements(insertion).unwrap(),
                CardBatchAction::delete_elements([target.clone()]).unwrap(),
                CardBatchAction::patch_element(target.clone(), patch),
                CardBatchAction::replace_element(target, element),
            ],
            key("batch"),
        )
        .unwrap();
    session.submit(&client, &option).await.unwrap();
    assert_eq!(
        session.next_sequence(),
        Some(UpdateSequence::new(9).unwrap())
    );

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 8);
    assert!(requests[0].starts_with("PATCH /open-apis/cardkit/v1/cards/card-1/settings "));
    assert!(requests[1].starts_with("POST /open-apis/cardkit/v1/cards/card-1/elements "));
    assert!(
        requests[2].starts_with("PUT /open-apis/cardkit/v1/cards/card-1/elements/stream_content ")
    );
    assert!(
        requests[3]
            .starts_with("PATCH /open-apis/cardkit/v1/cards/card-1/elements/stream_content ")
    );
    assert!(
        requests[4]
            .starts_with("PUT /open-apis/cardkit/v1/cards/card-1/elements/stream_content/content ")
    );
    assert!(requests[5].starts_with("PUT /open-apis/cardkit/v1/cards/card-1 "));
    assert!(
        requests[6]
            .starts_with("DELETE /open-apis/cardkit/v1/cards/card-1/elements/stream_content ")
    );
    assert!(requests[7].starts_with("POST /open-apis/cardkit/v1/cards/card-1/batch_update "));

    let bodies: Vec<_> = requests
        .iter()
        .map(|request| request_body(request))
        .collect();
    let keys = [
        "settings", "insert", "replace", "patch", "text", "document", "delete", "batch",
    ];
    for (index, body) in bodies.iter().enumerate() {
        assert_eq!(body["uuid"], keys[index]);
        assert_eq!(body["sequence"], (index + 1) as i64);
    }
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(bodies[0]["settings"].as_str().unwrap()).unwrap()
            ["config"]["update_multi"],
        true
    );
    let inserted: Vec<serde_json::Value> =
        serde_json::from_str(bodies[1]["elements"].as_str().unwrap()).unwrap();
    assert_eq!(inserted[0]["tag"], "markdown");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(bodies[3]["partial_element"].as_str().unwrap())
            .unwrap()["content"],
        "Updated"
    );
    assert_eq!(bodies[4]["content"], "Updated text");
    assert_eq!(bodies[5]["card"]["type"], "card_json");
    let actions: Vec<serde_json::Value> =
        serde_json::from_str(bodies[7]["actions"].as_str().unwrap()).unwrap();
    assert_eq!(actions.len(), 5);
    assert_eq!(actions[0]["action"], "partial_update_setting");
    assert_eq!(actions[1]["action"], "add_elements");
    assert_eq!(actions[2]["action"], "delete_elements");
    assert_eq!(actions[3]["action"], "partial_update_element");
    assert_eq!(actions[4]["action"], "update_element");
    assert_eq!(
        actions[0]["params"]["settings"]["config"]["update_multi"],
        true
    );
    assert_eq!(actions[1]["params"]["elements"][0]["tag"], "markdown");
    assert_eq!(
        actions[3]["params"]["partial_element"]["content"],
        "Updated"
    );
    assert_eq!(actions[4]["params"]["element"]["tag"], "markdown");
}

#[tokio::test]
async fn cardkit_template_instances_and_message_conversion_are_typed() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"msg":"ok","data":{"instance_id":"instance-1"}}"#,
        ),
        http_response(200, r#"{"code":0,"msg":"ok"}"#),
    ])
    .await;
    let client = client_for(addr);
    let option = common::tenant_option();
    let template = CardTemplate::new("tpl-1".parse().unwrap()).variables(
        TemplateVariables::new(serde_json::json!({"title": "Deployment"}).into()).unwrap(),
    );

    let created = client
        .cardkit_cards()
        .create_instance(&template, &option)
        .await
        .unwrap();
    let instance = created.instance_id().unwrap();
    assert_eq!(instance.as_str(), "instance-1");
    client
        .cardkit_cards()
        .update_instance(
            instance,
            TemplateVariables::new(JsonValue::from(serde_json::json!({"title": "Complete"})))
                .unwrap(),
            &option,
        )
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert!(requests[0].starts_with("POST /open-apis/cardkit/v1/card_instances "));
    assert!(requests[1].starts_with("PUT /open-apis/cardkit/v1/card_instances/instance-1 "));
    assert_eq!(request_body(&requests[0])["template_id"], "tpl-1");
    assert_eq!(
        request_body(&requests[1])["template_variable"]["title"],
        "Complete"
    );
}

#[test]
fn cardkit_mutation_inputs_reject_invalid_shapes_before_a_request() {
    assert!(CardSettings::new().validate().is_err());
    assert!(
        CardSettings::new()
            .config(Config {
                update_multi: Some(false),
                ..Config::new()
            })
            .validate()
            .is_err()
    );
    assert!(PartialCardElement::new(serde_json::json!({}).into()).is_err());
    assert!(PartialCardElement::new(serde_json::json!({"tag": "markdown"}).into()).is_err());
    assert!(ElementInsertion::new(ElementInsertionPosition::Append, []).is_err());
    assert!(CardBatchAction::delete_elements(Vec::new()).is_err());
    assert!(CardBatchAction::update_settings(CardSettings::new()).is_err());
    assert!("".parse::<TemplateId>().is_err());
    assert!(TemplateVariables::new(serde_json::json!(["not", "an", "object"]).into()).is_err());

    let insertion = ElementInsertion::new(
        ElementInsertionPosition::InsertBefore,
        [CardElement::new(Element::Markdown(Markdown::new("text")))],
    )
    .unwrap();
    assert!(insertion.validate().is_err());
    assert!(CardBatchAction::add_elements(insertion).is_err());

    for invalid_id in ["1bad", "bad-id", "x/y", "too_long_element_id_1"] {
        assert!(invalid_id.parse::<ElementId>().is_err());
    }
}

#[tokio::test]
async fn cardkit_rejects_invalid_element_ids_before_dispatch() {
    let (addr, _handle, requests) = mock_server_with_requests(Vec::new()).await;
    let client = client_for(addr);
    let mut session = CardKitUpdateSession::new("card-1".parse().unwrap());
    let before = ElementInsertion::new(
        ElementInsertionPosition::InsertBefore,
        [CardElement::new(Element::Markdown(Markdown::new("text")))],
    )
    .unwrap();
    let target = "valid_id".parse::<ElementId>().unwrap();
    assert!(before.target_element_id(target).validate().is_ok());
    for invalid in ["x/y", "bad-id", "1bad", "too_long_element_id_1"] {
        assert!(serde_json::from_value::<ElementId>(serde_json::json!(invalid)).is_err());
        let error = async {
            let target = invalid.parse::<ElementId>()?;
            session.prepare_delete(&target, IdempotencyKey::new("delete")?)?;
            session.submit(&client, &common::tenant_option()).await
        }
        .await
        .unwrap_err();
        assert!(
            matches!(error, larksuite_oapi_sdk_rs::LarkError::IllegalParam(field) if field.field == "element_id")
        );
    }
    assert_eq!(session.next_sequence(), Some(UpdateSequence::FIRST));
    assert!(requests.lock().unwrap().is_empty());
}

fn key(text: &str) -> IdempotencyKey {
    IdempotencyKey::new(text).unwrap()
}

fn restored(session: &CardKitUpdateSession) -> CardKitUpdateSession {
    serde_json::from_slice(&serde_json::to_vec(session).unwrap()).unwrap()
}

#[test]
fn checkpoints_reject_missing_sequences_and_changed_operation_shapes() {
    assert!(IdempotencyKey::new("界".repeat(64)).is_ok());
    for invalid in ["  ".to_string(), "key\r".to_string(), "界".repeat(65)] {
        assert!(IdempotencyKey::new(invalid).is_err());
    }
    for n in [
        json!(null),
        json!(0),
        json!(-1),
        json!(2147483648_i64),
        json!("1"),
    ] {
        assert!(serde_json::from_value::<UpdateSequence>(n).is_err());
    }
    let mut session = CardKitUpdateSession::resume(
        "private-card".parse().unwrap(),
        UpdateSequence::new(42).unwrap(),
    );
    let mut saved = serde_json::to_value(&session).unwrap();
    saved["position"].as_object_mut().unwrap().remove("value");
    assert!(serde_json::from_value::<CardKitUpdateSession>(saved).is_err());
    let target = "status".parse().unwrap();
    session
        .prepare_content(&target, "private-content", key("private-key"))
        .unwrap();
    let saved = serde_json::to_value(&session).unwrap();
    assert_eq!(saved["position"]["value"]["body"]["sequence"], 42);
    assert_eq!(saved["position"]["value"]["body"]["uuid"], "private-key");
    assert!(session.pending().is_some());
    assert!(!session.is_unconfirmed());
    let copy = restored(&session);
    assert!(copy.is_unconfirmed());
    let debug = format!("{copy:?} {:?}", copy.pending());
    assert!(!debug.contains("private-"));
    for (pointer, value) in [
        ("/position/value/operation", json!("settings")),
        ("/position/value/element_id", json!("bad-id")),
        ("/position/value/body/sequence", json!(0)),
        ("/position/value/body/sequence", Value::Null),
        ("/position/value/body/uuid", json!(" ")),
        ("/position/value/body/uuid", Value::Null),
        ("/position/value/body/content", json!("")),
        ("/position/state", json!("exhausted")),
        ("/card_id", json!("")),
    ] {
        let mut invalid = saved.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert!(
            serde_json::from_value::<CardKitUpdateSession>(invalid).is_err(),
            "{pointer}"
        );
    }
    for field in ["sequence", "uuid", "content"] {
        let mut invalid = saved.clone();
        invalid["position"]["value"]["body"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(
            serde_json::from_value::<CardKitUpdateSession>(invalid).is_err(),
            "{field}"
        );
    }
    assert!(session.prepare_delete(&target, key("other")).is_err());
    assert!(
        session
            .prepare_content(&target, "changed", key("private-key"))
            .is_err()
    );
    assert!(
        session
            .prepare_content(&target, "private-content", key("changed"))
            .is_err()
    );
    assert_eq!(serde_json::to_value(&session).unwrap(), saved);
}

#[tokio::test]
async fn direct_and_session_requests_validate_before_credentials_and_send_identical_bodies() {
    let ok = http_response(200, r#"{"code":0,"data":{}}"#);
    let (addr, server, requests) = mock_server_with_requests(vec![ok]).await;
    let client = LarkClient::builder("test_app", "test_secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let card = "card-1"
        .parse::<larksuite_oapi_sdk_rs::id::CardId>()
        .unwrap();
    let element = "status".parse().unwrap();
    let kit = client.cardkit();
    let mut session = CardKitUpdateSession::new(card.clone());
    let option = larksuite_oapi_sdk_rs::RequestOption::default();
    let sequence = UpdateSequence::FIRST;

    let invalid: CreateCardElementReqBody = serde_json::from_str(include_str!(
        "../fixtures/card_protocol/cardkit_v1/invalid_insert.json"
    ))
    .unwrap();
    assert!(
        kit.card_element
            .create(&card, &invalid, &option)
            .await
            .is_err()
    );
    for text in [String::new(), "界".repeat(100_001)] {
        assert!(
            session
                .prepare_content(&element, &text, key("long"))
                .is_err()
        );
        assert!(
            kit.card_element
                .content(
                    &card,
                    &element,
                    &ContentCardElementReqBody {
                        sequence,
                        uuid: None,
                        content: Some(text)
                    },
                    &option
                )
                .await
                .is_err()
        );
    }
    for settings in [
        "{}".to_owned(),
        r#"{"config":{"update_multi":false}}"#.into(),
        r#"{"config":{"streaming_mode":"true"}}"#.into(),
        "x".repeat(100_001),
    ] {
        assert!(
            kit.card
                .settings(
                    &card,
                    &SettingsCardReqBody {
                        sequence,
                        uuid: None,
                        settings: Some(settings)
                    },
                    &option
                )
                .await
                .is_err()
        );
    }
    for actions in [
        "[]",
        "{}",
        r#"[{"action":"delete_elements","params":{"element_ids":["1bad"]}}]"#,
        r#"[{"action":"add_elements","params":{"type":"insert_after","elements":[{"tag":"markdown"}]}}]"#,
    ] {
        assert!(
            kit.card
                .batch_update(
                    &card,
                    &BatchUpdateCardReqBody {
                        sequence,
                        uuid: None,
                        actions: Some(actions.to_owned())
                    },
                    &option
                )
                .await
                .is_err()
        );
    }
    for (kind, data) in [
        ("template", r#"{"template_id":"template"}"#),
        ("card_json", r#"{"schema":"1.0"}"#),
        (
            "card_json",
            r#"{"schema":"2.0","config":{"update_multi":true}}"#,
        ),
        (
            "card_json",
            r#"{"schema":"2.0","config":{"update_multi":"false"},"body":{"elements":[]}}"#,
        ),
    ] {
        assert!(
            kit.card
                .update(
                    &card,
                    &UpdateCardReqBody {
                        sequence,
                        uuid: None,
                        card: Some(CardContent {
                            r#type: Some(kind.into()),
                            data: Some(data.into())
                        }),
                    },
                    &option
                )
                .await
                .is_err()
        );
    }
    assert!(session.pending().is_none());
    assert!(requests.lock().unwrap().is_empty());
    let accepted = "界".repeat(100_000);
    session
        .prepare_content(&element, &accepted, key("exact"))
        .unwrap();
    let option = common::tenant_option();
    kit.card_element
        .content(
            &card,
            &element,
            &ContentCardElementReqBody {
                sequence,
                uuid: Some(key("exact")),
                content: Some(accepted),
            },
            &option,
        )
        .await
        .unwrap();
    session.submit(&client, &option).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(request_body(&requests[0]), request_body(&requests[1]));
    server.abort();
}

#[tokio::test]
async fn definite_rejection_frees_the_sequence_and_maximum_exhaustion_survives_restore() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":300302,"msg":"private-error","data":42}"#),
        common::http_response_with_headers(200, "X-Tt-Logid: final-log\r\n", r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let target = "answer".parse().unwrap();
    let option = common::tenant_option();
    let maximum = UpdateSequence::new(i32::MAX).unwrap();
    let mut session = CardKitUpdateSession::resume("card-1".parse().unwrap(), maximum);
    session
        .prepare_content(&target, "final", key("text"))
        .unwrap();
    let error = session.submit(&client, &option).await.unwrap_err();
    assert_eq!(error.submission_state(), SubmissionState::Rejected);
    assert_eq!(error.api_code(), Some(300302));
    assert_eq!(session.next_sequence(), Some(maximum));
    assert!(session.pending().is_none());
    session
        .prepare_batch(
            [CardBatchAction::delete_elements([target.clone()]).unwrap()],
            key("batch"),
        )
        .unwrap();
    session.submit(&client, &option).await.unwrap();
    let mut session = restored(&session);
    assert_eq!(session.next_sequence(), None);
    assert_eq!(
        session.last_confirmation().unwrap().log_id.as_deref(),
        Some("final-log")
    );
    assert_eq!(
        session.last_confirmation().unwrap().metadata.sequence,
        maximum
    );
    assert!(session.prepare_delete(&target, key("overflow")).is_err());
    assert!(session.submit(&client, &option).await.is_err());
    let mut invalid = serde_json::to_value(&session).unwrap();
    invalid["last_confirmation"]["metadata"]["sequence"] = 2.into();
    assert!(serde_json::from_value::<CardKitUpdateSession>(invalid).is_err());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(request_body(&requests[0])["sequence"], i32::MAX);
    assert_eq!(request_body(&requests[1])["sequence"], i32::MAX);
    server.abort();
}

#[tokio::test]
async fn the_first_attempt_binds_the_owner_across_a_lost_response_and_recovery() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        "HTTP/1.1 200 OK\r\nContent-Length: 25\r\n\r\n{".into(),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let other = LarkClient::builder("other-app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    let mut option = common::tenant_option();
    option.tenant_key = Some("tenant-a".to_owned());
    let mut changed = option.clone();
    changed.tenant_key = Some("tenant-b".to_owned());
    let mut invalid = changed.clone();
    invalid.file_upload = true;
    let mut session =
        CardKitUpdateSession::resume("card-1".parse().unwrap(), UpdateSequence::new(9).unwrap());
    let target = "answer".parse().unwrap();
    session.prepare_delete(&target, key("invalid")).unwrap();
    assert_eq!(
        session
            .submit(&other, &invalid)
            .await
            .unwrap_err()
            .submission_state(),
        SubmissionState::NotSubmitted,
    );
    assert!(session.pending().is_none());
    assert!(
        serde_json::to_value(&session)
            .unwrap()
            .get("owner")
            .is_none()
    );
    session.prepare_delete(&target, key("remove")).unwrap();
    let mut unbound = restored(&session);
    assert!(unbound.retry(&client, &option).await.is_err());
    assert!(unbound.bind_owner(&other, &changed).is_err());
    assert!(unbound.is_unconfirmed());
    assert!(requests.lock().unwrap().is_empty());
    assert_eq!(
        session
            .submit(&client, &option)
            .await
            .unwrap_err()
            .submission_state(),
        SubmissionState::Unconfirmed,
    );
    let saved = serde_json::to_string(&session).unwrap();
    assert!(!saved.contains("tenant-token"));
    let mut recovered: CardKitUpdateSession = serde_json::from_str(&saved).unwrap();
    assert!(recovered.retry(&other, &option).await.is_err());
    assert!(recovered.retry(&client, &changed).await.is_err());
    assert!(
        recovered
            .retry(&client, &common::tenant_option())
            .await
            .is_err()
    );
    assert!(recovered.is_unconfirmed());
    assert_eq!(requests.lock().unwrap().len(), 1);
    option.tenant_access_token = Some("rotated".into());
    recovered.retry(&client, &option).await.unwrap();
    assert_eq!(recovered.next_sequence().unwrap().get(), 10);
    assert!(recovered.bind_owner(&other, &option).is_err());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(request_body(&requests[0]), request_body(&requests[1]));
    assert!(requests[1].contains("Bearer rotated"));
    server.abort();
}

#[tokio::test]
async fn interrupted_response_preserves_the_original_request_even_if_a_retry_is_rejected() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 120\r\n\r\n{"
            .to_string(),
        http_response(200, r#"{"code":300302}"#),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let target = "answer".parse().unwrap();
    let option = common::tenant_option();
    let mut session = CardKitUpdateSession::new("card-1".parse().unwrap());
    session.prepare_delete(&target, key("remove")).unwrap();
    let error = session.submit(&client, &option).await.unwrap_err();
    assert_eq!(error.submission_state(), SubmissionState::Unconfirmed);
    assert!(session.is_unconfirmed());
    assert_eq!(requests.lock().unwrap().len(), 1);
    let mut session = restored(&session);
    assert_eq!(
        session
            .retry(&client, &option)
            .await
            .unwrap_err()
            .api_code(),
        Some(300302)
    );
    assert!(session.is_unconfirmed());
    assert!(
        session
            .prepare_content(&target, "changed", key("remove"))
            .is_err()
    );
    assert!(session.prepare_delete(&target, key("changed")).is_err());
    assert!(session.submit(&client, &option).await.is_err());
    assert_eq!(requests.lock().unwrap().len(), 2);
    session.retry(&client, &option).await.unwrap();
    assert_eq!(session.next_sequence().unwrap().get(), 2);
    assert!(!session.is_unconfirmed());
    assert!(session.retry(&client, &option).await.is_err());
    assert!(session.prepare_delete(&target, key("remove")).is_err());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in requests.iter() {
        common::check(
            request,
            "DELETE /open-apis/cardkit/v1/cards/card-1/elements/answer",
            "tenant-token",
            Some(serde_json::json!({"uuid":"remove","sequence":1})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn body_timeout_leaves_a_single_unconfirmed_request_with_its_original_fields() {
    let (addr, server, requests, _gate) = common::mock_server_with_gated_body(
        200,
        "Content-Type: application/json\r\nX-Tt-Logid: content-log\r\n",
        "{",
        vec![r#""code":0}"#],
    )
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .timeout(Duration::from_millis(250))
        .max_attempts(3)
        .build()
        .unwrap();
    let mut session = CardKitUpdateSession::new("card-1".parse().unwrap());
    let target = "answer".parse().unwrap();
    session
        .prepare_content(&target, "whole value", key("text"))
        .unwrap();
    session
        .bind_owner(&client, &common::tenant_option())
        .unwrap();
    let before = serde_json::to_vec(&session).unwrap();
    let error = tokio::time::timeout(
        Duration::from_secs(5),
        session.submit(&client, &common::tenant_option()),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert!(error.is_timeout());
    assert_eq!(error.submission_state(), SubmissionState::Unconfirmed);
    assert_eq!(error.log_id(), Some("content-log"));
    assert!(session.is_unconfirmed());
    assert!(session.prepare_delete(&target, key("changed")).is_err());
    assert_eq!(serde_json::to_vec(&session).unwrap(), before);
    assert_eq!(requests.lock().unwrap().len(), 1);
    server.abort();
}

#[tokio::test]
async fn cancellation_retains_the_prepared_operation_until_explicit_reconciliation() {
    let (addr, server, requests, _gate) = common::mock_server_with_gated_body(
        200,
        "Content-Type: application/json\r\n",
        "{",
        vec![r#""code":0}"#],
    )
    .await;
    let client = client_for(addr);
    let target = "answer".parse().unwrap();
    let option = common::tenant_option();
    let mut session = CardKitUpdateSession::new("card-1".parse().unwrap());
    session
        .prepare_content(&target, "never substitute", key("original"))
        .unwrap();
    session.bind_owner(&client, &option).unwrap();
    let snapshot = serde_json::to_vec(&session).unwrap();
    {
        let submission = session.submit(&client, &option);
        tokio::pin!(submission);
        let received = async {
            while requests.lock().unwrap().is_empty() {
                tokio::task::yield_now().await;
            }
        };
        tokio::select! {
            result = &mut submission => panic!("unexpected completion {result:?}"),
            _ = tokio::time::timeout(Duration::from_secs(5), received) => {},
        }
    }
    assert_eq!(requests.lock().unwrap().len(), 1);
    assert!(session.is_unconfirmed());
    assert_eq!(serde_json::to_vec(&session).unwrap(), snapshot);
    session.confirm_applied().unwrap();
    assert_eq!(session.next_sequence().unwrap().get(), 2);
    assert!(session.confirm_applied().is_err());
    assert!(session.last_confirmation().unwrap().status.is_none());
    let mut absent: CardKitUpdateSession = serde_json::from_slice(&snapshot).unwrap();
    absent.confirm_not_applied().unwrap();
    assert_eq!(absent.next_sequence(), Some(UpdateSequence::FIRST));
    absent.prepare_delete(&target, key("replacement")).unwrap();
    assert_eq!(requests.lock().unwrap().len(), 1);
    server.abort();
}
