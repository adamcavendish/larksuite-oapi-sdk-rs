mod common;

use common::{http_response, http_response_with_headers, mock_server_with_requests};

use larksuite_oapi_sdk_rs::card::v1::{Card, CardDocument, Div, Element, Header, Text};
use larksuite_oapi_sdk_rs::card::v2::{
    Body as V2Body, Card as V2Card, CardDocument as V2CardDocument, Config as V2Config,
    Element as V2Element, Markdown as V2Markdown, ValidationError as V2ValidationError,
};
use larksuite_oapi_sdk_rs::req::RequestOption;
use larksuite_oapi_sdk_rs::service::im::v1::{
    CreateMessageReqBody, MessageType, PatchMessageReqBody, ReplyMessageReqBody,
    UpdateMessageReqBody,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError};
fn div(content: impl Into<String>) -> Element {
    Element::Div(Div::new(Text::lark_md(content)))
}

fn v1_document(title: impl Into<String>, content: impl Into<String>) -> CardDocument {
    CardDocument::new(Card::new().header(Header::new(title)).element(div(content)))
        .expect("test Card JSON 1.0 document must be valid")
}

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("test_app_id", "test_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

#[test]
fn non_exhaustive_message_type_wrapper_serializes_as_string() {
    let known = CreateMessageReqBody::default().msg_type(MessageType::TEXT);
    let custom = CreateMessageReqBody::default().msg_type(MessageType::new("future_type"));

    assert_eq!(serde_json::to_value(known).unwrap()["msg_type"], "text");
    assert_eq!(
        serde_json::to_value(custom).unwrap()["msg_type"],
        "future_type"
    );
}

#[test]
fn reply_in_thread_body_serializes() {
    let body = ReplyMessageReqBody {
        msg_type: Some("text".to_string()),
        content: Some(r#"{"text":"hello"}"#.to_string()),
        reply_in_thread: Some(true),
        uuid: Some("uuid-1".to_string()),
    };

    let json = serde_json::to_value(&body).unwrap();
    assert_eq!(json["msg_type"], "text");
    assert_eq!(json["reply_in_thread"], true);
    assert_eq!(json["content"], r#"{"text":"hello"}"#);
}

#[test]
fn message_request_uuid_builders_serialize() {
    let create = CreateMessageReqBody::default().uuid("create-uuid");
    let reply = ReplyMessageReqBody::default()
        .reply_in_thread(true)
        .uuid("reply-uuid");

    let create_json = serde_json::to_value(create).unwrap();
    let reply_json = serde_json::to_value(reply).unwrap();
    assert_eq!(create_json["uuid"], "create-uuid");
    assert_eq!(reply_json["uuid"], "reply-uuid");
    assert_eq!(reply_json["reply_in_thread"], true);
}

#[tokio::test]
async fn im_writes_retry_after_504_only_with_a_nonblank_uuid() {
    let option = RequestOption {
        user_access_token: Some("test-user".into()),
        ..Default::default()
    };
    for reply in [false, true] {
        for uuid in [None, Some(" "), Some("same-message")] {
            let (addr, handle, requests) = mock_server_with_requests(vec![
                http_response(504, "{}"),
                http_response(200, r#"{"code":0,"data":{"message_id":"msg"}}"#),
            ])
            .await;
            let client = client_for(addr);
            let result = if reply {
                let body = ReplyMessageReqBody {
                    uuid: uuid.map(str::to_owned),
                    ..Default::default()
                };
                client
                    .im()
                    .message
                    .reply("message", &body, &option)
                    .await
                    .map(|_| ())
            } else {
                let body = CreateMessageReqBody {
                    uuid: uuid.map(str::to_owned),
                    ..Default::default()
                };
                client
                    .im()
                    .message
                    .create("chat_id", &body, &option)
                    .await
                    .map(|_| ())
            };
            let requests = requests.lock().unwrap();
            if uuid == Some("same-message") {
                result.unwrap();
                assert_eq!(requests.len(), 2);
                for request in requests.iter() {
                    let (_, body) = request.split_once("\r\n\r\n").unwrap();
                    assert_eq!(
                        serde_json::from_str::<serde_json::Value>(body).unwrap()["uuid"],
                        "same-message"
                    );
                }
            } else {
                assert!(matches!(result, Err(LarkError::ServerTimeout(_))));
                assert_eq!(requests.len(), 1);
            }
            handle.abort();
        }
    }
}

#[tokio::test]
async fn single_attempt_writes_decode_api_errors_even_with_the_download_flag() {
    let (addr, _server, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":230001,"msg":"invalid message"}"#,
    )])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_retries(0)
        .build()
        .unwrap();
    let option = RequestOption {
        user_access_token: Some("test-user".into()),
        file_download: true,
        ..Default::default()
    };
    let result = client
        .im()
        .message
        .reply("message", &ReplyMessageReqBody::default(), &option)
        .await;
    assert!(matches!(result, Err(LarkError::Api(error)) if error.code == 230001));
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn im_create_without_uuid_does_not_follow_a_write_redirect() {
    let (addr, handle, requests) = mock_server_with_requests(vec![
        http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let option = RequestOption {
        user_access_token: Some("test-user".into()),
        ..Default::default()
    };
    let result = client_for(addr)
        .im()
        .message
        .create("chat_id", &CreateMessageReqBody::default(), &option)
        .await;
    assert!(matches!(result, Err(LarkError::Http(aioduct::Error::Status(code))) if code == 307));
    assert_eq!(requests.lock().unwrap().len(), 1);
    handle.abort();
}

#[test]
fn card_document_must_validate_before_an_outbound_transport_can_use_it() {
    let error = V2CardDocument::new(V2Card::new()).unwrap_err();

    assert_eq!(error, V2ValidationError::V2RequiresSharedCard);
}

#[test]
fn card_can_be_sent_as_reply_and_patched_later() {
    let card = v1_document("Working", "Preparing answer");

    let reply = ReplyMessageReqBody::interactive_card(&card)
        .unwrap()
        .reply_in_thread(true);
    let reply_json = serde_json::to_value(&reply).unwrap();
    assert_eq!(reply_json["msg_type"], "interactive");
    assert_eq!(reply_json["reply_in_thread"], true);

    let reply_content: serde_json::Value =
        serde_json::from_str(reply_json["content"].as_str().unwrap()).unwrap();
    assert_eq!(reply_content["header"]["title"]["content"], "Working");

    let updated = v1_document("Done", "Final answer");
    let patch = PatchMessageReqBody::interactive_card(&updated).unwrap();
    let patch_json = serde_json::to_value(&patch).unwrap();
    let patch_content: serde_json::Value =
        serde_json::from_str(patch_json["content"].as_str().unwrap()).unwrap();
    assert_eq!(patch_content["header"]["title"]["content"], "Done");
}

#[test]
fn card_can_be_created_and_updated_as_interactive_message() {
    let card = v1_document("Live", "Initial");
    let create = CreateMessageReqBody::interactive_card("oc_group", &card).unwrap();
    let create_json = serde_json::to_value(&create).unwrap();
    assert_eq!(create_json["receive_id"], "oc_group");
    assert_eq!(create_json["msg_type"], "interactive");

    let update = UpdateMessageReqBody::interactive_card(&card).unwrap();
    let update_json = serde_json::to_value(&update).unwrap();
    assert_eq!(update_json["msg_type"], "interactive");
    assert!(update_json["content"].as_str().unwrap().contains("Live"));
}

#[test]
fn card_json_v2_document_can_use_the_same_im_transport_seam() {
    let document = V2CardDocument::new(
        V2Card::new()
            .config(V2Config::new().update_multi())
            .body(V2Body::new().element(V2Element::Markdown(V2Markdown::new("Ready")))),
    )
    .expect("test Card JSON 2.0 document must be valid");

    let create = CreateMessageReqBody::interactive_card("oc_group", &document).unwrap();
    let content: serde_json::Value =
        serde_json::from_str(create.content.as_deref().expect("card content")).unwrap();
    assert_eq!(content["schema"], "2.0");
    assert_eq!(content["body"]["elements"][0]["tag"], "markdown");
}

#[tokio::test]
async fn reply_card_then_patch_uses_typed_im_methods() {
    let reply_resp = r#"{"code":0,"msg":"ok","data":{"message_id":"om_live"}}"#;
    let patch_resp = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, reply_resp),
        http_response(200, patch_resp),
    ])
    .await;

    let client = client_for(addr);
    let card = v1_document("Working", "Preparing answer");
    let body = ReplyMessageReqBody::interactive_card(&card)
        .unwrap()
        .reply_in_thread(true);

    let sent = client
        .im()
        .message
        .reply("om_root", &body, &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(sent.data.unwrap().message_id.as_deref(), Some("om_live"));

    let final_card = v1_document("Done", "Final answer");
    let patch = PatchMessageReqBody::interactive_card(&final_card).unwrap();
    let patched = client
        .im()
        .message
        .patch("om_live", &patch, &RequestOption::default())
        .await
        .unwrap();
    assert!(patched.success());

    let request_dump = requests.lock().unwrap().join("\n---\n");
    assert!(request_dump.contains("POST /open-apis/im/v1/messages/om_root/reply"));
    assert!(request_dump.contains("PATCH /open-apis/im/v1/messages/om_live"));
    assert!(request_dump.contains(r#""reply_in_thread":true"#));
    assert!(request_dump.contains(r#""msg_type":"interactive"#));
    assert!(request_dump.contains("Working"));
    assert!(request_dump.contains("Done"));
}
