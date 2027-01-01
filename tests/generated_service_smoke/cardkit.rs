use larksuite_oapi_sdk_rs::card::cardkit::UpdateSequence;
use larksuite_oapi_sdk_rs::service::cardkit::{CardContent, DeleteCardElementReqBody};
use larksuite_oapi_sdk_rs::{LarkError, ResponseFieldFailure, SubmissionState};

use super::prelude::*;

fn entity_request() -> CreateCardReqBody {
    serde_json::from_str(include_str!(
        "../fixtures/card_protocol/cardkit_v1/streaming_document.json"
    ))
    .unwrap()
}

// ── Cardkit ──

#[tokio::test]
async fn cardkit_card_instance_by_query_smoke() {
    let create_body = r#"{"code":0,"msg":"ok","data":{"instance_id":"private-instance/中%20"}}"#;
    let empty_body = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, create_body),
        http_response(200, empty_body),
    ])
    .await;

    let client = client_for(addr);
    let create_request = CreateCardInstanceReqBody {
        template_id: Some("template-1".parse().unwrap()),
        template_variable: Some(json_value!({"title":"Card"})),
    };
    let update_request = UpdateCardInstanceReqBody {
        template_variable: Some(json_value!({"title":"Updated"})),
    };

    let create_resp = client
        .cardkit()
        .card_instance
        .create_by_query(
            &CreateCardkitInstanceQuery::new(&create_request),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();
    let update_resp = client
        .cardkit()
        .card_instance
        .update_by_query(
            &UpdateCardkitInstanceQuery::new(create_resp.instance_id().unwrap(), &update_request),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();

    assert!(create_resp.success());
    assert!(!format!("{create_resp:?}").contains("private-"));
    assert!(update_resp.success());
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("POST /open-apis/cardkit/v1/card_instances "));
    assert!(
        request.contains(
            "PUT /open-apis/cardkit/v1/card_instances/private-instance%2F%E4%B8%AD%2520 "
        )
    );
    assert!(request.contains(r#""template_id":"template-1""#));
    assert!(request.contains(r#""title":"Card""#));
    assert!(request.contains(r#""title":"Updated""#));
}

#[tokio::test]
async fn cardkit_card_by_query_smoke() {
    let value_body = r#"{"code":0,"msg":"ok","data":{"card_id":"private-card/?中%20"}}"#;
    let empty_body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, value_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
    ])
    .await;

    let client = client_for(addr);
    let create_body = entity_request();
    let update_body = UpdateCardReqBody {
        card: Some(CardContent {
            r#type: create_body.r#type.clone(),
            data: create_body.data.clone(),
        }),
        sequence: UpdateSequence::FIRST,
        uuid: None,
    };
    let batch_body: BatchUpdateCardReqBody = serde_json::from_str(include_str!(
        "../fixtures/card_protocol/cardkit_v1/batch_update.json"
    ))
    .unwrap();
    let settings_body = SettingsCardReqBody {
        sequence: UpdateSequence::new(7).unwrap(),
        uuid: None,
        settings: Some(r#"{"config":{"streaming_mode":false}}"#.into()),
    };

    let create_resp = client
        .cardkit()
        .card
        .create_by_query(
            &CreateCardkitCardQuery::new(&create_body),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();
    assert!(!format!("{create_resp:?}").contains("private-"));
    let card = create_resp.card_id().unwrap();
    let update_resp = client
        .cardkit()
        .card
        .update_by_query(
            &UpdateCardkitCardQuery::new(card, &update_body),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();
    let batch_resp = client
        .cardkit()
        .card
        .batch_update_by_query(
            &BatchUpdateCardkitCardQuery::new(card, &batch_body),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();
    let settings_resp = client
        .cardkit()
        .card
        .settings_by_query(
            &SettingsCardkitCardQuery::new(card, &settings_body),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();

    assert!(create_resp.success());
    assert!(update_resp.success());
    assert!(batch_resp.success());
    assert!(settings_resp.success());
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("POST /open-apis/cardkit/v1/cards "));
    assert!(request.contains("PUT /open-apis/cardkit/v1/cards/private-card%2F%3F%E4%B8%AD%2520 "));
    assert!(request.contains(
        "POST /open-apis/cardkit/v1/cards/private-card%2F%3F%E4%B8%AD%2520/batch_update "
    ));
    assert!(
        request.contains(
            "PATCH /open-apis/cardkit/v1/cards/private-card%2F%3F%E4%B8%AD%2520/settings "
        )
    );
}

#[tokio::test]
async fn cardkit_card_element_by_query_smoke() {
    let empty_body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, empty_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
        http_response(200, empty_body),
    ])
    .await;

    let client = client_for(addr);
    let create_body: CreateCardElementReqBody = serde_json::from_str(include_str!(
        "../fixtures/card_protocol/cardkit_v1/element_create.json"
    ))
    .unwrap();
    let update_body: UpdateCardElementReqBody = serde_json::from_str(include_str!(
        "../fixtures/card_protocol/cardkit_v1/element_update.json"
    ))
    .unwrap();
    let delete_body: DeleteCardElementReqBody = serde_json::from_str(include_str!(
        "../fixtures/card_protocol/cardkit_v1/element_delete.json"
    ))
    .unwrap();
    let patch_body: PatchCardElementReqBody = serde_json::from_str(include_str!(
        "../fixtures/card_protocol/cardkit_v1/element_patch.json"
    ))
    .unwrap();
    let content_body = ContentCardElementReqBody {
        sequence: UpdateSequence::new(6).unwrap(),
        content: Some("Complete".into()),
        uuid: None,
    };

    let create_resp = client
        .cardkit()
        .card_element
        .create_by_query(
            &CreateCardkitElementQuery::new(&"card-1".parse().unwrap(), &create_body),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();
    let update_resp = client
        .cardkit()
        .card_element
        .update_by_query(
            &UpdateCardkitElementQuery::new(
                &"card-1".parse().unwrap(),
                &"element_1".parse().unwrap(),
                &update_body,
            ),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();
    let delete_resp = client
        .cardkit()
        .card_element
        .delete_by_query(
            &DeleteCardkitElementQuery::new(
                &"card-1".parse().unwrap(),
                &"element_1".parse().unwrap(),
                &delete_body,
            ),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();
    let patch_resp = client
        .cardkit()
        .card_element
        .patch_by_query(
            &PatchCardkitElementQuery::new(
                &"card-1".parse().unwrap(),
                &"element_1".parse().unwrap(),
                &patch_body,
            ),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();
    let content_resp = client
        .cardkit()
        .card_element
        .content_by_query(
            &ContentCardkitElementQuery::new(
                &"card-1".parse().unwrap(),
                &"element_1".parse().unwrap(),
                &content_body,
            ),
            &crate::common::tenant_option(),
        )
        .await
        .unwrap();

    assert!(create_resp.success());
    assert!(update_resp.success());
    assert!(delete_resp.success());
    assert!(patch_resp.success());
    assert!(content_resp.success());
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("POST /open-apis/cardkit/v1/cards/card-1/elements "));
    assert!(request.contains("PUT /open-apis/cardkit/v1/cards/card-1/elements/element_1 "));
    assert!(request.contains("DELETE /open-apis/cardkit/v1/cards/card-1/elements/element_1 "));
    assert!(request.contains("PATCH /open-apis/cardkit/v1/cards/card-1/elements/element_1 "));
    assert!(request.contains("PUT /open-apis/cardkit/v1/cards/card-1/elements/element_1/content "));
}

#[tokio::test]
async fn cardkit_receipt_ids_distinguish_missing_and_invalid_values() {
    let fixtures = [
        r#"{"code":0}"#,
        r#"{"code":0,"data":{}}"#,
        r#"{"code":0,"data":{"card_id":{"echo":"private"}}}"#,
        r#"{"code":0,"data":{"instance_id":""}}"#,
    ];
    let (addr, server, requests) = mock_server_with_requests(
        fixtures
            .into_iter()
            .map(|body| {
                http_response_with_headers(
                    200,
                    "X-Tt-Logid: receipt-id\r\nContent-Type: application/json\r\n",
                    body,
                )
            })
            .collect(),
    )
    .await;
    let client = client_for(addr);
    let cardkit = client.cardkit();
    for (index, field) in ["data", "data.card_id", "data.card_id", "data.instance_id"]
        .into_iter()
        .enumerate()
    {
        let error = if index == 3 {
            cardkit
                .card_instance
                .create(
                    &CreateCardInstanceReqBody {
                        template_id: Some("template".parse().unwrap()),
                        template_variable: None,
                    },
                    &crate::common::tenant_option(),
                )
                .await
                .unwrap_err()
        } else {
            cardkit
                .card
                .create(&entity_request(), &crate::common::tenant_option())
                .await
                .unwrap_err()
        };
        assert_eq!(error.status(), Some(200));
        assert_eq!(error.log_id(), Some("receipt-id"));
        assert_eq!(error.submission_state(), SubmissionState::InvalidReceipt);
        assert!(!format!("{error:?} {error}").contains("private"));
        if index < 2 {
            assert!(
                matches!(error,LarkError::MissingResponseField{field: actual,..} if actual==field)
            );
        } else {
            assert!(
                matches!(error,LarkError::InvalidResponseField{field: actual, reason:ResponseFieldFailure::Invalid,..} if actual==field)
            );
        }
    }
    assert_eq!(requests.lock().unwrap().len(), 4);
    server.abort();
}
