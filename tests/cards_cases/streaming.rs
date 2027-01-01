use larksuite_oapi_sdk_rs::card::cardkit::{
    CardDocument, CardEntityMessage, CardKitUpdateSession, CardUpdateMetadata, IdempotencyKey,
    UpdateSequence,
};
use larksuite_oapi_sdk_rs::card::template::TemplateMessage;
use larksuite_oapi_sdk_rs::card::v2::{Body, Card, Config, Element, Markdown};
use larksuite_oapi_sdk_rs::id::{CardId, ElementId};
use larksuite_oapi_sdk_rs::service::im::v1::{
    Destination, OutboundContent, Recipient, SendMessage,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError};

use crate::common::{self, http_response, mock_server_with_requests};

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("test_app_id", "test_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

fn streaming_document() -> CardDocument {
    CardDocument::new(
        Card::new()
            .config(Config::new().update_multi().streaming_mode(true))
            .body(Body::new().element(Element::Markdown(
                Markdown::new("Preparing").element_id("stream_content"),
            ))),
    )
    .expect("valid shared Card JSON 2.0 document")
}

#[test]
fn cardkit_document_rejects_invalid_card_and_serializes_card_json_envelopes() {
    assert!(CardDocument::new(Card::new()).is_err());

    let document = streaming_document();
    let create = document.create_request().unwrap();
    assert_eq!(create.r#type.as_deref(), Some("card_json"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(create.data.as_deref().unwrap()).unwrap(),
        serde_json::to_value(document.card()).unwrap(),
    );

    let metadata = CardUpdateMetadata::new(
        IdempotencyKey::new("update-1").unwrap(),
        UpdateSequence::new(7).unwrap(),
    );
    let update = document.update_request(&metadata).unwrap();
    assert_eq!(
        update.uuid.as_ref().map(IdempotencyKey::as_str),
        Some("update-1")
    );
    assert_eq!(update.sequence.get(), 7);
    assert_eq!(update.card.unwrap().r#type.as_deref(), Some("card_json"));

    assert!(IdempotencyKey::new("").is_err());
    assert!(UpdateSequence::new(0).is_err());
}

#[test]
fn cardkit_entity_message_serializes_as_the_documented_im_envelope() {
    let message = CardEntityMessage::new("card-1".parse().unwrap());
    assert_eq!(message.card_id().as_str(), "card-1");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&message.to_content().unwrap()).unwrap(),
        serde_json::json!({"type": "card", "data": {"card_id": "card-1"}}),
    );

    assert!(OutboundContent::card(&message).is_ok());
    assert!("".parse::<CardId>().is_err());
    assert!("   ".parse::<CardId>().is_err());
}

#[tokio::test]
async fn cardkit_helpers_create_update_and_stream_in_sequence() {
    let create_body = r#"{"code":0,"msg":"ok","data":{"card_id":"card-1"}}"#;
    let send_body = r#"{"code":0,"msg":"ok","data":{"message_id":"om_card-1"}}"#;
    let update_body = r#"{"code":0,"msg":"ok","data":{}}"#;
    let empty_body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, create_body),
        http_response(200, send_body),
        http_response(200, update_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
    ])
    .await;

    let client = client_for(addr);
    let document = streaming_document();
    let option = common::tenant_option();
    let created = client
        .cardkit_cards()
        .create(&document, &option)
        .await
        .unwrap();
    let card_id = created.card_id().unwrap().clone();
    let entity = CardEntityMessage::new(card_id.clone());
    let send = SendMessage::new(
        Destination::Create(Recipient::Chat("oc_card".parse().unwrap())),
        OutboundContent::card(&entity).unwrap(),
    );
    let receipt = client.im().message.send(&send, &option).await.unwrap();
    assert_eq!(receipt.message_id().as_str(), "om_card-1");
    common::check(
        &requests.lock().unwrap()[1],
        "POST /open-apis/im/v1/messages?receive_id_type=chat_id",
        "tenant-token",
        Some(
            serde_json::json!({"msg_type":"interactive","receive_id":"oc_card","content":entity.to_content().unwrap()}),
        ),
    );

    let metadata = CardUpdateMetadata::new(
        IdempotencyKey::new("full-update").unwrap(),
        UpdateSequence::new(5).unwrap(),
    );
    let mut updates = CardKitUpdateSession::resume(card_id, metadata.sequence);
    updates
        .prepare_document(&document, metadata.idempotency_key)
        .unwrap();
    let update = updates.submit(&client, &option).await.unwrap();
    assert!(update.success());
    assert!(update.data.is_some());
    assert_eq!(
        updates.next_sequence(),
        Some(UpdateSequence::new(6).unwrap())
    );

    let element = "stream_content".parse().unwrap();
    for (text, key, expected) in [
        ("Preparing", "content-1", 7),
        ("Preparing complete", "content-2", 8),
    ] {
        updates
            .prepare_content(&element, text, IdempotencyKey::new(key).unwrap())
            .unwrap();
        updates.submit(&client, &option).await.unwrap();
        assert_eq!(
            updates.next_sequence(),
            Some(UpdateSequence::new(expected).unwrap())
        );
    }

    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("POST /open-apis/cardkit/v1/cards "));
    assert!(request.contains("POST /open-apis/im/v1/messages?receive_id_type=chat_id "));
    assert!(request.contains("PUT /open-apis/cardkit/v1/cards/card-1 "));
    assert!(
        request.contains("PUT /open-apis/cardkit/v1/cards/card-1/elements/stream_content/content ")
    );
    assert!(request.contains(r#""type":"card_json""#));
    assert!(request.contains(r#"\"type\":\"card\",\"data\":{\"card_id\":\"card-1\"}"#));
    assert!(request.contains(r#""uuid":"full-update""#));
    assert!(request.contains(r#""sequence":5"#));
    assert!(request.contains(r#""uuid":"content-1""#));
    assert!(request.contains(r#""content":"Preparing""#));
    assert!(request.contains(r#""sequence":6"#));
    assert!(request.contains(r#""uuid":"content-2""#));
    assert!(request.contains(r#""content":"Preparing complete""#));
    assert!(request.contains(r#""sequence":7"#));
}

#[test]
fn cardkit_stream_rejects_empty_identifiers() {
    assert!("".parse::<CardId>().is_err());
    assert!("".parse::<ElementId>().is_err());
}

#[tokio::test]
async fn failed_content_update_keeps_its_sequence_for_retry() {
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(500, r#"{"code":999,"msg":"retry"}"#),
        http_response(200, r#"{"code":0,"msg":"ok"}"#),
    ])
    .await;
    let client = client_for(addr);
    let option = common::tenant_option();
    let key = IdempotencyKey::new("retry-content").unwrap();
    let mut updates = CardKitUpdateSession::new("card-1".parse().unwrap());
    updates.bind_owner(&client, &option).unwrap();
    let element = "stream_content".parse().unwrap();
    updates.prepare_content(&element, "Preparing", key).unwrap();
    let snapshot = serde_json::to_vec(&updates).unwrap();
    assert!(updates.submit(&client, &option).await.is_err());
    assert_eq!(updates.next_sequence(), Some(UpdateSequence::FIRST));
    let mut updates: CardKitUpdateSession = serde_json::from_slice(&snapshot).unwrap();
    assert!(updates.is_unconfirmed());
    assert!(updates.submit(&client, &option).await.is_err());
    updates.retry(&client, &option).await.unwrap();
    assert_eq!(
        updates.next_sequence(),
        Some(UpdateSequence::new(2).unwrap())
    );

    let request = requests.lock().unwrap().join("\n");
    assert_eq!(request.matches(r#""sequence":1"#).count(), 2);
}

#[test]
fn cardkit_limits_count_the_encoded_documents_characters() {
    let document = |content: String| {
        CardDocument::new(
            Card::new()
                .config(Config::new().update_multi())
                .body(Body::new().element(Element::Markdown(Markdown::new(content)))),
        )
        .unwrap()
    };
    let metadata = CardUpdateMetadata::new(
        IdempotencyKey::new("replace").unwrap(),
        UpdateSequence::new(4).unwrap(),
    );
    let overhead = document(String::new())
        .create_request()
        .unwrap()
        .data
        .unwrap()
        .chars()
        .count();
    let exact_update = document("é".repeat(1_000_000 - overhead));
    assert!(exact_update.update_request(&metadata).is_ok());
    let too_large_for_update = document("é".repeat(1_000_001 - overhead));
    assert!(matches!(
        too_large_for_update.update_request(&metadata),
        Err(LarkError::IllegalParam(reason)) if reason.field == "data"
    ));
    assert!(too_large_for_update.create_request().is_ok());
    let exact_create = document("x".repeat(3_000_000 - overhead));
    assert!(exact_create.create_request().is_ok());
    let too_large_for_create = document("x".repeat(3_000_001 - overhead));
    assert!(matches!(
        too_large_for_create.create_request(),
        Err(LarkError::IllegalParam(reason)) if reason.field == "data"
    ));
}

#[tokio::test]
async fn cardkit_template_entity_uses_one_escaped_data_object_and_never_submits_invalid_bindings() {
    #[derive(serde::Serialize)]
    struct Variables {
        count: u32,
    }

    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"msg":"ok","data":{"card_id":"card-1"}}"#,
    )])
    .await;
    let client = client_for(addr);
    let option = common::tenant_option();
    let oversized = TemplateMessage::new("template-1".parse().unwrap())
        .template_variable("body", serde_json::json!("x".repeat(3_000_001)))
        .unwrap();
    assert!(matches!(
        client
            .cardkit_cards()
            .create_from_template(&oversized, &option)
            .await,
        Err(LarkError::IllegalParam(reason)) if reason.field == "data"
    ));
    assert!(requests.lock().unwrap().is_empty());

    let template =
        TemplateMessage::with_variables("template-1".parse().unwrap(), Variables { count: 0 })
            .unwrap()
            .template_version_name("1.0.0")
            .unwrap();
    let response = client
        .cardkit_cards()
        .create_from_template(&template, &option)
        .await
        .unwrap();
    assert_eq!(response.card_id().unwrap().as_str(), "card-1");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("POST /open-apis/cardkit/v1/cards "));
    let (_, body) = requests[0].split_once("\r\n\r\n").unwrap();
    let actual: serde_json::Value = serde_json::from_str(body).unwrap();
    let expected: serde_json::Value = serde_json::from_str(include_str!(
        "../fixtures/card_protocol/cardkit_v1/template_entity.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[cfg(feature = "messaging")]
mod delivery {
    use std::time::{Duration, UNIX_EPOCH};

    use larksuite_oapi_sdk_rs::card::cardkit::{
        CardContentStream, CardDelivery, CardDocument, CardKitUpdateSession, DeliveryStatus,
        IdempotencyKey, StreamStatus,
    };
    use larksuite_oapi_sdk_rs::card::v2;
    use larksuite_oapi_sdk_rs::service::im::{Destination, Message, Recipient};
    use larksuite_oapi_sdk_rs::{LarkClient, RequestOption, SubmissionState};
    use serde_json::{Value, json};

    use super::{client_for, streaming_document};
    use crate::common::{
        check, http_response, http_response_with_headers, mock_server_with_requests, success,
        tenant_option,
    };

    fn document() -> v2::CardDocument {
        v2::CardDocument::new(streaming_document().into_card()).unwrap()
    }

    fn key(text: &str) -> IdempotencyKey {
        IdempotencyKey::new(text).unwrap()
    }

    fn destination() -> Destination {
        Destination::Create(Recipient::Chat("oc_card".parse().unwrap()))
    }

    fn entity() -> String {
        success(json!({"card_id":"7371713483664506900"}))
    }

    fn message() -> String {
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Tt-Logid: delivery-log\r\n",
            r#"{"code":0,"data":{"message_id":"om_displayed","chat_id":"oc_card","thread_id":"omt_thread","body":{"content":"private-reply"}}}"#,
        )
    }

    fn ok() -> String {
        http_response(200, r#"{"code":0}"#)
    }

    fn save_restore<T: serde::Serialize + serde::de::DeserializeOwned>(state: &T) -> T {
        let data = serde_json::to_string(state).unwrap();
        assert!(!data.contains("tenant-token"));
        assert!(!data.contains("private-reply"));
        serde_json::from_str(&data).unwrap()
    }

    fn body(request: &str) -> Value {
        serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap()
    }

    async fn created(client: &LarkClient) -> CardDelivery {
        CardDelivery::create(
            client,
            &document(),
            destination(),
            "deliver-once",
            &tenant_option(),
        )
        .await
        .unwrap()
    }

    async fn delivered(client: &LarkClient) -> CardDelivery {
        let mut delivery = created(client).await;
        delivery.prepare_delivery().unwrap();
        delivery.submit(client, &tenant_option()).await.unwrap();
        delivery
    }

    fn stream(delivery: CardDelivery) -> CardContentStream {
        CardContentStream::new(
            delivery,
            "stream_content".parse().unwrap(),
            Duration::from_secs(60),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn one_entity_one_delivery_across_processes_and_full_document_fallback() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            entity(),
            message(),
            http_response(200, r#"{"code":300302}"#),
            ok(),
        ])
        .await;
        let client = client_for(addr);
        let option = tenant_option();
        let mut delivery = created(&client).await;
        assert_eq!(delivery.status(), DeliveryStatus::Created);
        assert_eq!(delivery.target(), Some((&destination(), "deliver-once")));
        assert_eq!(delivery.card_id().unwrap().as_str(), "7371713483664506900");
        assert!(delivery.created_at().is_some());
        assert!(delivery.updates_mut().is_err());
        assert!(delivery.submit(&client, &option).await.is_err());
        assert!(delivery.prepare_ordinary(&document(), "wrong").is_err());
        let mut delivery = save_restore(&delivery);
        delivery.prepare_delivery().unwrap();
        assert_eq!(delivery.status(), DeliveryStatus::Prepared);
        let mut uncertain = save_restore(&delivery);
        assert_eq!(uncertain.status(), DeliveryStatus::Unconfirmed);
        assert!(uncertain.prepare_delivery().is_err());
        assert!(uncertain.submit(&client, &option).await.is_err());
        let receipt = delivery.submit(&client, &option).await.unwrap();
        uncertain.confirm_delivered(&receipt).unwrap();
        for mut confirmed in [save_restore(&delivery), uncertain] {
            assert_eq!(confirmed.status(), DeliveryStatus::Delivered);
            let saved = confirmed.receipt().unwrap();
            assert_eq!(saved.message_id(), receipt.message_id());
            assert_eq!(saved.thread_id.as_ref().unwrap().as_str(), "omt_thread");
            assert_eq!(saved.log_id.as_deref(), Some("delivery-log"));
            assert!(confirmed.prepare_delivery().is_err());
            assert!(confirmed.submit(&client, &option).await.is_err());
            assert!(confirmed.prepare_ordinary(&document(), "wrong").is_err());
            assert!(
                confirmed
                    .patch_ordinary(&client, &document(), &option)
                    .await
                    .is_err()
            );
            assert!(confirmed.confirm_not_delivered().is_err());
        }
        let updates = delivery.updates_mut().unwrap();
        updates
            .prepare_content(&"stream_content".parse().unwrap(), "new", key("text"))
            .unwrap();
        assert_eq!(
            updates
                .submit(&client, &option)
                .await
                .unwrap_err()
                .api_code(),
            Some(300302)
        );
        updates
            .prepare_document(&CardDocument::from(&document()), key("replace"))
            .unwrap();
        updates.submit(&client, &option).await.unwrap();
        assert_eq!(updates.next_sequence().unwrap().get(), 2);
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        assert!(requests[0].starts_with("POST /open-apis/cardkit/v1/cards "));
        check(
            &requests[1],
            "POST /open-apis/im/v1/messages?receive_id_type=chat_id",
            "tenant-token",
            Some(
                serde_json::from_str(include_str!(
                    "../fixtures/card_protocol/cardkit_v1/entity_delivery.json"
                ))
                .unwrap(),
            ),
        );
        assert!(requests[2].starts_with(
            "PUT /open-apis/cardkit/v1/cards/7371713483664506900/elements/stream_content/content "
        ));
        assert!(requests[3].starts_with("PUT /open-apis/cardkit/v1/cards/7371713483664506900 "));
        assert_eq!(
            body(&requests[2]),
            json!({"content":"new","uuid":"text","sequence":1})
        );
        assert_eq!(body(&requests[3])["sequence"], 1);
        assert_eq!(body(&requests[3])["uuid"], "replace");
        server.abort();
    }

    #[tokio::test]
    async fn delivery_and_updates_keep_the_creating_application_and_explicit_tenant() {
        let (addr, server, requests) =
            mock_server_with_requests(vec![entity(), message(), ok()]).await;
        let client = client_for(addr);
        let other = LarkClient::builder("other", "secret")
            .base_url(format!("http://{addr}"))
            .build()
            .unwrap();
        let option = tenant_option();
        let mut changed = option.clone();
        changed.tenant_key = Some("other-tenant".to_owned());
        let mut delivery = save_restore(&created(&client).await);
        delivery.prepare_delivery().unwrap();
        assert!(delivery.submit(&other, &option).await.is_err());
        assert!(delivery.submit(&client, &changed).await.is_err());
        let mut user = option.clone();
        user.user_access_token = Some("user-token".into());
        assert!(delivery.submit(&client, &user).await.is_err());
        user.tenant_access_token = None;
        assert!(delivery.submit(&client, &user).await.is_err());
        assert_eq!(delivery.status(), DeliveryStatus::Prepared);
        assert_eq!(requests.lock().unwrap().len(), 1);
        delivery.submit(&client, &option).await.unwrap();
        let mut restored = save_restore(&delivery);
        let session = restored.updates_mut().unwrap();
        let target = "stream_content".parse().unwrap();
        session
            .prepare_content(&target, "done", key("last"))
            .unwrap();
        let mut pending = save_restore(session);
        assert!(pending.retry(&other, &option).await.is_err());
        assert!(pending.retry(&client, &changed).await.is_err());
        assert!(pending.is_unconfirmed());
        assert_eq!(requests.lock().unwrap().len(), 2);
        session.submit(&client, &option).await.unwrap();
        assert_eq!(requests.lock().unwrap().len(), 3);
        server.abort();
    }

    #[tokio::test]
    async fn missing_ids_or_ambiguous_delivery_never_trigger_another_send() {
        for (response, expected) in [
            (success(json!({})), SubmissionState::InvalidReceipt),
            (
                success(json!({"message_id":"om_wrong","msg_type":"interactive"})),
                SubmissionState::InvalidReceipt,
            ),
            (
                success(json!({"message_id":"om_wrong","deleted":true,"chat_id":"oc_card"})),
                SubmissionState::InvalidReceipt,
            ),
            (
                success(
                    json!({"message_id":"om_wrong","upper_message_id":"om_outer","chat_id":"oc_card"}),
                ),
                SubmissionState::InvalidReceipt,
            ),
            (
                success(json!({"message_id":"om_wrong","msg_type":"text","chat_id":"oc_card"})),
                SubmissionState::InvalidReceipt,
            ),
            (
                success(json!({"message_id":" "})),
                SubmissionState::InvalidReceipt,
            ),
            (
                http_response(400, r#"{"code":230049}"#),
                SubmissionState::Unconfirmed,
            ),
            (
                "HTTP/1.1 200 OK\r\nContent-Length: 25\r\n\r\n{".into(),
                SubmissionState::Unconfirmed,
            ),
        ] {
            let (addr, server, requests) =
                mock_server_with_requests(vec![entity(), response]).await;
            let client = client_for(addr);
            let option = tenant_option();
            let mut delivery = created(&client).await;
            delivery.prepare_delivery().unwrap();
            let error = delivery.submit(&client, &option).await.unwrap_err();
            assert_eq!(error.submission_state(), expected);
            assert_eq!(delivery.status(), DeliveryStatus::Unconfirmed);
            let mut restored = save_restore(&delivery);
            assert_eq!(restored.target(), Some((&destination(), "deliver-once")));
            assert!(restored.submit(&client, &option).await.is_err());
            assert!(restored.prepare_ordinary(&document(), "other").is_err());
            assert!(restored.prepare_delivery().is_err());
            assert!(restored.updates_mut().is_err());
            assert!(
                restored
                    .patch_ordinary(&client, &document(), &option)
                    .await
                    .is_err()
            );
            assert_eq!(requests.lock().unwrap().len(), 2);
            server.abort();
        }
    }

    #[tokio::test]
    async fn history_confirmation_checks_card_type_target_and_identifiers_without_resending() {
        let (addr, server, requests) = mock_server_with_requests(vec![entity()]).await;
        let client = client_for(addr);
        let mut delivery = created(&client).await;
        delivery.prepare_delivery().unwrap();
        let mut pending = save_restore(&delivery);
        for value in [
            json!({"message_id":"om_other","msg_type":"text","chat_id":"oc_card"}),
            json!({"message_id":"om_other","msg_type":"interactive","chat_id":"oc_other"}),
            json!({"message_id":"om_other","msg_type":"interactive"}),
            json!({"message_id":"om_other","msg_type":"interactive","chat_id":"oc_card","deleted":true}),
            json!({"message_id":"om_other","msg_type":"interactive","chat_id":"oc_card","upper_message_id":"om_outer"}),
            json!({"msg_type":"interactive","chat_id":"oc_card"}),
            json!({"message_id":"","msg_type":"interactive","chat_id":"oc_card"}),
            json!({"message_id":"om_card","msg_type":"interactive","chat_id":"oc_card","root_id":false}),
        ] {
            let invalid: Message = serde_json::from_value(value).unwrap();
            assert!(pending.confirm_from_history(&invalid).is_err());
            assert_eq!(pending.status(), DeliveryStatus::Unconfirmed);
        }
        let verified = serde_json::from_value(json!({
            "message_id":"om_verified","msg_type":"interactive","chat_id":"oc_card",
            "parent_id":"om_parent","root_id":"om_root","thread_id":"omt_thread",
        }))
        .unwrap();
        pending.confirm_from_history(&verified).unwrap();
        assert!(pending.confirm_from_history(&verified).is_err());
        let mut restored = save_restore(&pending);
        assert_eq!(restored.status(), DeliveryStatus::Delivered);
        let receipt = restored.receipt().unwrap();
        assert_eq!(receipt.message_id().as_str(), "om_verified");
        assert_eq!(receipt.root_id.as_ref().unwrap().as_str(), "om_root");
        assert_eq!(receipt.parent_id.as_ref().unwrap().as_str(), "om_parent");
        assert_eq!(receipt.thread_id.as_ref().unwrap().as_str(), "omt_thread");
        assert!(receipt.status.is_none());
        assert!(restored.prepare_delivery().is_err());
        let mut absent = save_restore(&delivery);
        absent.confirm_not_delivered().unwrap();
        assert_eq!(absent.status(), DeliveryStatus::NotDelivered);
        absent.prepare_ordinary(&document(), "shared").unwrap();
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }

    #[tokio::test]
    async fn invalid_target_or_key_is_checked_before_creating_an_entity_and_empty_creation_fails() {
        let (addr, server, requests) =
            mock_server_with_requests(vec![success(json!({})), success(json!({"card_id":""}))])
                .await;
        let client = client_for(addr);
        for (target, uuid) in [
            (Destination::Create(Recipient::Email("bad".into())), "key"),
            (destination(), " "),
        ] {
            let error = CardDelivery::create(
                &client,
                &document(),
                target,
                uuid,
                &RequestOption::default(),
            )
            .await
            .unwrap_err();
            assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
        }
        assert!(requests.lock().unwrap().is_empty());
        for _ in 0..2 {
            let error =
                CardDelivery::create(&client, &document(), destination(), "key", &tenant_option())
                    .await
                    .unwrap_err();
            assert_eq!(error.submission_state(), SubmissionState::InvalidReceipt);
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(
            requests
                .iter()
                .all(|request| request.starts_with("POST /open-apis/cardkit/v1/cards "))
        );
        server.abort();
    }

    #[tokio::test]
    async fn ordinary_fallback_is_explicit_and_recovers_without_any_entity_sequence() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            entity(),
            http_response(200, r#"{"code":230054}"#),
            message(),
            ok(),
        ])
        .await;
        let client = client_for(addr);
        let option = tenant_option();
        let mut delivery = created(&client).await;
        delivery.prepare_delivery().unwrap();
        assert_eq!(
            delivery
                .submit(&client, &option)
                .await
                .unwrap_err()
                .submission_state(),
            SubmissionState::Rejected
        );
        assert_eq!(requests.lock().unwrap().len(), 2);
        assert_eq!(delivery.status(), DeliveryStatus::NotDelivered);
        assert!(
            delivery
                .prepare_ordinary(&document(), "deliver-once")
                .is_err()
        );
        let large = v2::CardDocument::new(
            v2::Card::new()
                .config(v2::Config::new().update_multi())
                .body(
                    v2::Body::new()
                        .element(v2::Element::Markdown(v2::Markdown::new("\"".repeat(8000)))),
                ),
        )
        .unwrap();
        assert!(serde_json::to_vec(&large).unwrap().len() < 30 * 1024);
        assert!(delivery.prepare_ordinary(&large, "oversized").is_err());
        assert_eq!(delivery.status(), DeliveryStatus::NotDelivered);
        assert_eq!(delivery.target(), Some((&destination(), "deliver-once")));
        assert!(delivery.card_id().is_some());
        delivery.prepare_ordinary(&document(), "fallback").unwrap();
        let mut uncertain = save_restore(&delivery);
        assert_eq!(uncertain.status(), DeliveryStatus::Unconfirmed);
        assert!(uncertain.prepare_delivery().is_err());
        let receipt = delivery.submit(&client, &option).await.unwrap();
        let mut ordinary = save_restore(&delivery);
        let existing = CardDelivery::ordinary(&receipt).unwrap();
        assert_eq!(existing.status(), DeliveryStatus::Ordinary);
        assert_eq!(
            existing.receipt().unwrap().message_id(),
            receipt.message_id()
        );
        assert!(existing.updates().is_none());
        assert_eq!(ordinary.status(), DeliveryStatus::Ordinary);
        assert_eq!(
            ordinary.receipt().unwrap().message_id(),
            receipt.message_id()
        );
        assert!(ordinary.updates().is_none());
        assert!(ordinary.card_id().is_none());
        assert!(ordinary.prepare_delivery().is_err());
        let saved = serde_json::to_string(&ordinary).unwrap();
        assert!(!saved.contains("sequence"));
        assert!(!saved.contains("card_id"));
        ordinary
            .patch_ordinary(&client, &document(), &option)
            .await
            .unwrap();
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        assert_eq!(body(&requests[2])["uuid"], "fallback");
        assert_eq!(body(&requests[2])["receive_id"], "oc_card");
        let content: Value =
            serde_json::from_str(body(&requests[2])["content"].as_str().unwrap()).unwrap();
        assert_eq!(content["schema"], "2.0");
        assert!(requests[3].starts_with("PATCH /open-apis/im/v1/messages/om_displayed "));
        server.abort();
    }

    #[tokio::test]
    async fn expired_entities_do_not_submit_or_update() {
        let (addr, server, requests) = mock_server_with_requests(vec![entity()]).await;
        let client = client_for(addr);
        let delivery = created(&client).await;
        let mut saved = serde_json::to_value(&delivery).unwrap();
        saved["request"]["display"]["created_at"] = serde_json::to_value(UNIX_EPOCH).unwrap();
        let mut expired: CardDelivery = serde_json::from_value(saved).unwrap();
        assert!(expired.prepare_delivery().is_err());
        let mut session = CardKitUpdateSession::new(expired.card_id().unwrap().clone())
            .with_creation_time(UNIX_EPOCH);
        session
            .prepare_delete(&"status".parse().unwrap(), key("invalid"))
            .unwrap();
        assert!(session.submit(&client, &tenant_option()).await.is_err());
        assert!(session.pending().is_none());
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }

    #[tokio::test]
    async fn final_snapshot_replaces_buffered_text_and_finish_bypasses_the_interval() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            entity(),
            message(),
            ok(),
            ok(),
            http_response_with_headers(200, "X-Tt-Logid: finished\r\n", r#"{"code":0,"data":{}}"#),
        ])
        .await;
        let client = client_for(addr);
        let option = tenant_option();
        let mut stream = stream(delivered(&client).await);
        assert!(!stream.flush(&client, &option).await.unwrap());
        stream.push("Preparing", key("stream-content-1")).unwrap();
        assert!(stream.is_due());
        assert!(stream.prepare_flush().unwrap());
        assert!(stream.push("late", key("wrong")).is_err());
        assert!(stream.flush(&client, &option).await.unwrap());
        tokio::time::pause();
        stream.push("Preparing part", key("discarded")).unwrap();
        assert!(!stream.is_due());
        tokio::time::advance(Duration::from_secs(61)).await;
        assert!(stream.is_due());
        tokio::time::resume();
        let mut stream = save_restore(&stream);
        assert!(!stream.is_due());
        stream.push("Preparing complete", key("final")).unwrap();
        assert!(!stream.is_due());
        stream.prepare_finish(key("stream-close")).unwrap();
        assert!(stream.push("older", key("stale")).is_err());
        let last = stream.finish(&client, &option).await.unwrap();
        assert_eq!(last.log_id.as_deref(), Some("finished"));
        assert_eq!(last.metadata.sequence.get(), 3);
        let mut finished = save_restore(&stream);
        assert_eq!(finished.status(), StreamStatus::Finished);
        assert_eq!(
            finished
                .finish(&client, &option)
                .await
                .unwrap()
                .metadata
                .sequence
                .get(),
            3
        );
        assert!(finished.push("late", key("stale")).is_err());
        assert!(finished.flush(&client, &option).await.is_err());
        assert!(finished.prepare_finish(key("again")).is_err());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 5);
        check(
            &requests[2],
            "PUT /open-apis/cardkit/v1/cards/7371713483664506900/elements/stream_content/content",
            "tenant-token",
            Some(
                serde_json::from_str(include_str!(
                    "../fixtures/card_protocol/cardkit_v1/streaming_content.json"
                ))
                .unwrap(),
            ),
        );
        assert_eq!(
            body(&requests[3]),
            json!({"uuid":"final","content":"Preparing complete","sequence":2})
        );
        check(
            &requests[4],
            "PATCH /open-apis/cardkit/v1/cards/7371713483664506900/settings",
            "tenant-token",
            Some(
                serde_json::from_str(include_str!(
                    "../fixtures/card_protocol/cardkit_v1/stream_finish.json"
                ))
                .unwrap(),
            ),
        );
        server.abort();
    }

    #[tokio::test]
    async fn stream_checkpoints_reject_invalid_delivery_sequence_phase_and_element_data() {
        let (addr, server, requests) = mock_server_with_requests(vec![entity(), message()]).await;
        let client = client_for(addr);
        let mut stream = stream(delivered(&client).await);
        stream.push("text", key("snapshot")).unwrap();
        let saved = serde_json::to_value(&stream).unwrap();
        for (path, new_value) in [
            ("/delivery/receipt/message_id", json!("")),
            ("/delivery/receipt/status", json!(500)),
            ("/delivery/updates/created_at", Value::Null),
            ("/delivery/updates/owner", Value::Null),
            ("/delivery/updates/position/value", json!(0)),
            ("/phase/buffered/content", json!("")),
            ("/element_id", json!("1bad")),
        ] {
            let mut invalid = saved.clone();
            *invalid.pointer_mut(path).unwrap() = new_value;
            assert!(
                serde_json::from_value::<CardContentStream>(invalid).is_err(),
                "{path}"
            );
        }
        let mut maximum = saved;
        maximum["delivery"]["updates"]["position"]["value"] = json!(i32::MAX);
        assert!(serde_json::from_value::<CardContentStream>(maximum).is_err());

        stream.prepare_finish(key("close")).unwrap();
        let saved = serde_json::to_value(&stream).unwrap();
        for (path, new_value) in [
            ("/phase/close_key", json!("snapshot")),
            ("/phase/phase", json!("finished")),
            ("/element_id", json!("another")),
            (
                "/delivery/updates/position/value/body/sequence",
                json!(i32::MAX),
            ),
        ] {
            let mut invalid = saved.clone();
            *invalid.pointer_mut(path).unwrap() = new_value;
            assert!(
                serde_json::from_value::<CardContentStream>(invalid).is_err(),
                "{path}"
            );
        }
        let mut confirmed = save_restore(&stream);
        confirmed.confirm_applied().unwrap();
        assert_eq!(confirmed.status(), StreamStatus::Closing);
        let mut changed = serde_json::to_value(&confirmed).unwrap();
        let mut stale = changed.clone();
        stale["phase"]["buffered"] = json!({"content":"older","key":"stale"});
        assert!(serde_json::from_value::<CardContentStream>(stale).is_err());
        changed["delivery"]["updates"]["position"]["value"]["body"]["settings"] =
            json!(r#"{"config":{"streaming_mode":true}}"#);
        assert!(serde_json::from_value::<CardContentStream>(changed).is_err());
        assert_eq!(requests.lock().unwrap().len(), 2);
        server.abort();
    }

    #[tokio::test]
    async fn the_final_sequence_is_only_available_to_close_the_stream() {
        let (addr, server, requests) =
            mock_server_with_requests(vec![entity(), message(), ok(), ok()]).await;
        let client = client_for(addr);
        let option = tenant_option();
        let mut saved = serde_json::to_value(stream(delivered(&client).await)).unwrap();
        saved["delivery"]["updates"]["position"]["value"] = json!(i32::MAX - 1);
        let mut stream: CardContentStream = serde_json::from_value(saved).unwrap();
        stream.push("last text", key("snapshot")).unwrap();
        assert!(stream.prepare_flush().unwrap());
        let mut invalid = serde_json::to_value(&stream).unwrap();
        invalid["delivery"]["updates"]["position"]["value"]["body"]["sequence"] = json!(i32::MAX);
        assert!(serde_json::from_value::<CardContentStream>(invalid).is_err());
        assert!(stream.flush(&client, &option).await.unwrap());
        let mut stream = save_restore(&stream);
        assert!(stream.push("too late", key("extra")).is_err());
        assert!(!stream.prepare_flush().unwrap());
        assert!(!stream.flush(&client, &option).await.unwrap());
        stream.prepare_finish(key("close")).unwrap();
        let last = stream.finish(&client, &option).await.unwrap();
        assert_eq!(last.metadata.sequence.get(), i32::MAX);
        let finished = save_restore(&stream);
        assert_eq!(finished.status(), StreamStatus::Finished);
        assert!(
            finished
                .delivery()
                .updates()
                .unwrap()
                .next_sequence()
                .is_none()
        );
        let mut invalid = serde_json::to_value(&finished).unwrap();
        invalid["phase"] = json!({"phase":"open","buffered":null});
        assert!(serde_json::from_value::<CardContentStream>(invalid).is_err());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        assert_eq!(body(&requests[2])["sequence"], i32::MAX - 1);
        assert_eq!(body(&requests[3])["sequence"], i32::MAX);
        assert_eq!(body(&requests[3])["uuid"], "close");
        server.abort();
    }

    #[tokio::test]
    async fn shutdown_can_checkpoint_after_each_write_and_reconcile_a_lost_confirmation() {
        let (addr, server, requests) =
            mock_server_with_requests(vec![entity(), message(), ok(), ok()]).await;
        let client = client_for(addr);
        let option = tenant_option();
        let mut stream = stream(delivered(&client).await);
        stream.push("complete", key("complete")).unwrap();
        stream.prepare_finish(key("close")).unwrap();
        assert_eq!(
            stream.finish_step(&client, &option).await.unwrap(),
            StreamStatus::Closing
        );
        assert_eq!(requests.lock().unwrap().len(), 3);
        let mut saved = save_restore(&stream);
        assert!(saved.finish_step(&client, &option).await.is_err());
        assert_eq!(requests.lock().unwrap().len(), 3);
        assert_eq!(
            stream.finish_step(&client, &option).await.unwrap(),
            StreamStatus::Finished
        );
        saved.confirm_applied().unwrap();
        assert!(saved.confirm_applied().is_err());
        assert_eq!(
            saved.finish_step(&client, &option).await.unwrap(),
            StreamStatus::Finished
        );
        assert_eq!(
            saved
                .finish(&client, &option)
                .await
                .unwrap()
                .metadata
                .sequence
                .get(),
            2
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        assert_eq!(body(&requests[2])["content"], "complete");
        assert_eq!(body(&requests[3])["uuid"], "close");
        server.abort();
    }

    #[tokio::test]
    async fn retrying_shutdown_never_overwrites_the_final_snapshot() {
        let (addr, server, requests) = mock_server_with_requests(vec![
            entity(),
            message(),
            http_response(200, r#"{"code":300302}"#),
            ok(),
            "HTTP/1.1 200 OK\r\nContent-Length: 32\r\n\r\n{".into(),
            ok(),
        ])
        .await;
        let client = client_for(addr);
        let option = tenant_option();
        let mut stream = stream(delivered(&client).await);
        stream.push("private-final", key("last-text")).unwrap();
        assert!(stream.prepare_finish(key("last-text")).is_err());
        stream.prepare_finish(key("stop")).unwrap();
        assert!(stream.finish(&client, &option).await.is_err());
        assert_eq!(stream.status(), StreamStatus::FinalContent);
        assert!(stream.push("late", key("stale")).is_err());
        assert_eq!(
            stream
                .finish(&client, &option)
                .await
                .unwrap_err()
                .submission_state(),
            SubmissionState::Unconfirmed
        );
        assert_eq!(stream.status(), StreamStatus::Closing);
        let mut restored = save_restore(&stream);
        assert!(restored.finish(&client, &option).await.is_err());
        assert!(restored.push("late", key("stale")).is_err());
        assert_eq!(requests.lock().unwrap().len(), 5);
        restored.retry_pending(&client, &option).await.unwrap();
        assert_eq!(restored.status(), StreamStatus::Finished);
        assert!(!format!("{restored:?}").contains("private-"));
        assert_eq!(
            restored
                .finish(&client, &option)
                .await
                .unwrap()
                .metadata
                .sequence
                .get(),
            2
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 6);
        assert_eq!(body(&requests[2]), body(&requests[3]));
        assert_eq!(
            body(&requests[3]),
            json!({"content":"private-final","uuid":"last-text","sequence":1})
        );
        assert_eq!(body(&requests[4]), body(&requests[5]));
        assert_eq!(body(&requests[4])["uuid"], "stop");
        assert_eq!(body(&requests[4])["sequence"], 2);
        server.abort();
    }
}
