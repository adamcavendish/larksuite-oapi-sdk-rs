mod common;

use common::{http_response, mock_server_with_requests};

use larksuite_oapi_sdk_rs::card::cardkit::{
    CardDocument, CardEntityMessage, CardUpdateMetadata, IdempotencyKey, UpdateSequence,
};
use larksuite_oapi_sdk_rs::card::template::TemplateMessage;
use larksuite_oapi_sdk_rs::card::v2::{Body, Card, Config, Element, Markdown};
use larksuite_oapi_sdk_rs::id::{CardId, ElementId};
use larksuite_oapi_sdk_rs::service::im::v1::{
    Destination, OutboundContent, Recipient, SendMessage,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError};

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
    assert_eq!(update.uuid.as_deref(), Some("update-1"));
    assert_eq!(update.sequence, Some(7));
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
    let mut updates = client
        .cardkit_cards()
        .resume_update_session(card_id, metadata.sequence);
    let update = updates
        .replace_document(&document, &metadata.idempotency_key, &option)
        .await
        .unwrap();
    assert!(update.success());
    assert!(update.data.is_some());
    assert_eq!(
        updates.next_sequence(),
        Some(UpdateSequence::new(6).unwrap())
    );

    let mut stream = updates.content_stream("stream_content".parse().unwrap());
    stream
        .replace(
            "Preparing",
            &IdempotencyKey::new("content-1").unwrap(),
            &option,
        )
        .await
        .unwrap();
    assert_eq!(
        stream.next_sequence(),
        Some(UpdateSequence::new(7).unwrap())
    );
    stream
        .replace(
            "Preparing complete",
            &IdempotencyKey::new("content-2").unwrap(),
            &option,
        )
        .await
        .unwrap();
    assert_eq!(
        stream.next_sequence(),
        Some(UpdateSequence::new(8).unwrap())
    );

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
    let mut updates = client
        .cardkit_cards()
        .update_session("card-1".parse().unwrap());
    let mut stream = updates.content_stream("stream_content".parse().unwrap());

    assert!(stream.replace("Preparing", &key, &option).await.is_err());
    assert_eq!(
        stream.next_sequence(),
        Some(UpdateSequence::new(1).unwrap())
    );
    stream.replace("Preparing", &key, &option).await.unwrap();
    assert_eq!(
        stream.next_sequence(),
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
        "fixtures/card_protocol/cardkit_v1/template_entity.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}
