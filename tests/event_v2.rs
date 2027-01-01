use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use larksuite_oapi_sdk_rs::card::template::TemplateMessage;
use larksuite_oapi_sdk_rs::card::v1::{Card, CardDocument, Element, Markdown};
use larksuite_oapi_sdk_rs::event::{
    CallbackAction, CallbackCard, CardAction, CardActionHandler, CardActionTriggerResponse,
    CardHandlerResult, CustomResp, EventBase, EventDispatcher, EventReq, EventResp, EventV2Body,
    LegacyCardActionResponse, Toast, ToastI18n, ToastLevel,
};
use larksuite_oapi_sdk_rs::events::p1::{AppTicketEvent, P1MessageReceiveV1};
use larksuite_oapi_sdk_rs::http_handler;
use serde::Deserialize;
use tokio::time::{Instant, sleep};
use tracing_subscriber::fmt::writer::{MakeWriter, MakeWriterExt};

// ── EventResp ──

#[test]
fn webhook_debug_hides_tokens_challenges_and_callback_data() {
    let request = EventReq {
        headers: HashMap::from([("cookie".into(), vec!["private-session".into()])]),
        body: vec![251, 253, 255],
        request_uri: "/private-uri".into(),
    };
    let event: EventV2Body = serde_json::from_value(serde_json::json!({
        "header": {"token": "private-verification", "tenant_key": "private-tenant"},
        "event": {"body": "private-body"},
        "challenge": "private-challenge",
        "token": "private-top"
    }))
    .unwrap();
    let legacy: EventBase = serde_json::from_str(r#"{"token":"private-token"}"#).unwrap();
    let message: P1MessageReceiveV1 = serde_json::from_str(r#"{"text":"private-text"}"#).unwrap();
    let ticket: AppTicketEvent =
        serde_json::from_str(r#"{"app_ticket":"private-ticket"}"#).unwrap();
    let mut response = EventResp::error(403, "private-reason");
    response
        .headers
        .insert("X-Example".into(), "private-header".into());
    response.body = vec![251, 253, 255];
    let custom = CustomResp {
        status_code: 201,
        body: [(
            "private-key".into(),
            serde_json::json!("private-value").into(),
        )]
        .into(),
    };
    let callback = CardHandlerResult::Json(serde_json::json!("private-callback").into());
    let values: &[&dyn std::fmt::Debug] = &[
        &request,
        &event,
        &event.header,
        &legacy,
        &message,
        &ticket,
        &custom,
        &callback,
        &response,
    ];
    for value in values {
        for output in [format!("{value:?}"), format!("{value:#?}")] {
            assert!(
                !output.contains("private") && !output.contains("251"),
                "{output}"
            );
        }
    }
    assert!(format!("{response:?}").contains("403"));
    assert_eq!(request.body, [251, 253, 255]);
    assert_eq!(
        serde_json::to_value(event).unwrap()["header"]["token"],
        "private-verification"
    );
}

#[test]
fn event_resp_success_has_json_content_type() {
    let resp = EventResp::success(serde_json::json!({"ok": true})).unwrap();
    assert_eq!(resp.status_code, 200);
    assert_eq!(
        resp.headers.get("Content-Type").unwrap(),
        "application/json"
    );
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(parsed["ok"], true);
}

#[test]
fn event_resp_error_has_msg() {
    let resp = EventResp::error(500, "internal error");
    assert_eq!(resp.status_code, 500);
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(parsed["msg"], "internal error");
}

// ── EventDispatcher: url_verification with wrong token ──

#[tokio::test]
async fn url_verification_wrong_token_rejected() {
    let dispatcher = EventDispatcher::new("correct_token", "");
    let body = serde_json::json!({
        "type": "url_verification",
        "token": "wrong_token",
        "challenge": "test"
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

#[tokio::test]
async fn url_verification_empty_token_accepts_any() {
    let dispatcher = EventDispatcher::new("", "");
    let body = serde_json::json!({
        "type": "url_verification",
        "token": "anything",
        "challenge": "abc"
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(parsed["challenge"], "abc");
}

// ── EventDispatcher: encrypted body ──

#[tokio::test]
async fn encrypted_url_verification() {
    use base64::Engine as _;
    use sha2::{Digest, Sha256};

    let encrypt_key = "test_encrypt_key";
    let plaintext = serde_json::json!({
        "type": "url_verification",
        "token": "",
        "challenge": "encrypted_challenge"
    });
    let plaintext_str = serde_json::to_string(&plaintext).unwrap();

    let key_bytes: [u8; 32] = {
        let mut h = Sha256::new();
        h.update(encrypt_key.as_bytes());
        h.finalize().into()
    };

    let iv: [u8; 16] = [1; 16];
    let ciphertext = {
        use aes::cipher::{BlockModeEncrypt, KeyIvInit};
        type Aes256CbcEnc = cbc::Encryptor<aes::Aes256>;

        let pad_len = 16 - (plaintext_str.len() % 16);
        let mut buf = plaintext_str.as_bytes().to_vec();
        buf.extend(std::iter::repeat_n(pad_len as u8, pad_len));
        let buf_len = buf.len();
        let enc = Aes256CbcEnc::new_from_slices(&key_bytes, &iv).unwrap();
        enc.encrypt_padded::<aes::cipher::block_padding::NoPadding>(&mut buf, buf_len)
            .unwrap()
            .to_vec()
    };

    let mut combined = iv.to_vec();
    combined.extend_from_slice(&ciphertext);
    let encoded = base64::engine::general_purpose::STANDARD.encode(&combined);

    let encrypted_body = serde_json::json!({ "encrypt": encoded });

    let dispatcher = EventDispatcher::new("", encrypt_key);
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&encrypted_body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(parsed["challenge"], "encrypted_challenge");
}

// ── EventDispatcher: callback handler ──

#[tokio::test]
async fn callback_handler_returns_custom_response() {
    let dispatcher = EventDispatcher::new("", "").on_callback("card.action", |_val| async {
        Ok(serde_json::json!({"toast": {"type": "success"}}))
    });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev1",
            "event_type": "card.action",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {"action": "click"}
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(parsed["toast"]["type"], "success");
}

// ── EventDispatcher: handler error returns 500 ──

#[tokio::test]
async fn event_handler_error_returns_500() {
    let dispatcher = EventDispatcher::new("", "").on_event("test.event_v1", |_val| async {
        Err::<(), _>(larksuite_oapi_sdk_rs::error::LarkError::Event(
            larksuite_oapi_sdk_rs::EventError::Handler,
        ))
    });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev2",
            "event_type": "test.event_v1",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {}
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── EventDispatcher: invalid utf8 body ──

#[tokio::test]
async fn invalid_utf8_body_returns_500() {
    let dispatcher = EventDispatcher::new("", "");
    let req = EventReq {
        headers: Default::default(),
        body: vec![0xFF, 0xFE],
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── EventDispatcher: invalid json body ──

#[tokio::test]
async fn invalid_json_body_returns_500() {
    let dispatcher = EventDispatcher::new("", "");
    let req = EventReq {
        headers: Default::default(),
        body: b"not json".to_vec(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── EventDispatcher: skip_sign_verify ──

#[tokio::test]
async fn skip_sign_verify_bypasses_signature_check() {
    let received = Arc::new(Mutex::new(false));
    let received_clone = Arc::clone(&received);

    let dispatcher = EventDispatcher::new("", "some_encrypt_key")
        .skip_sign_verify()
        .on_event("test.event_v1", move |_val| {
            let r = Arc::clone(&received_clone);
            async move {
                *r.lock().unwrap() = true;
                Ok(())
            }
        });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev3",
            "event_type": "test.event_v1",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {}
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert!(*received.lock().unwrap());
}

// ── CardActionHandler: url verification ──

#[tokio::test]
async fn card_handler_url_verification() {
    let handler = CardActionHandler::new_json("token123", "", |_action: CardAction| async {
        Ok(serde_json::json!({}))
    });

    let body = serde_json::json!({
        "type": "url_verification",
        "token": "token123",
        "challenge": "card_challenge"
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 200);
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(parsed["challenge"], "card_challenge");
}

#[tokio::test]
async fn card_handler_wrong_verification_token() {
    let handler = CardActionHandler::new_json("correct", "", |_action: CardAction| async {
        Ok(serde_json::json!({}))
    });

    let body = serde_json::json!({
        "type": "url_verification",
        "token": "wrong",
        "challenge": "test"
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── CardActionHandler: action dispatch ──

#[tokio::test]
async fn card_handler_dispatches_action() {
    let received_action = Arc::new(Mutex::new(None::<CallbackAction>));
    let received_clone = Arc::clone(&received_action);

    let handler = CardActionHandler::new_json("", "", move |action: CardAction| {
        let r = Arc::clone(&received_clone);
        async move {
            *r.lock().unwrap() = action.action;
            Ok(serde_json::json!({"status": "handled"}))
        }
    })
    .skip_sign_verify();

    let body = serde_json::json!({
        "open_id": "ou_123",
        "user_id": "u_456",
        "open_message_id": "om_789",
        "open_chat_id": "oc_abc",
        "tenant_key": "tk_1",
        "token": "",
        "action": {"tag": "button", "value": {"key": "val"}},
        "host": "",
        "delivery_type": ""
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 200);

    let action_val = received_action.lock().unwrap().clone().unwrap();
    assert_eq!(action_val.tag().unwrap(), Some("button"));
}

// ── EventDispatcher: SHA-256 signature verification ──

fn compute_sha256_sig(timestamp: &str, nonce: &str, key: &str, body: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut content = String::new();
    content.push_str(timestamp);
    content.push_str(nonce);
    content.push_str(key);
    content.push_str(&String::from_utf8_lossy(body));
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}

fn compute_sha1_sig(timestamp: &str, nonce: &str, key: &str, body: &str) -> String {
    use sha1::{Digest, Sha1};
    let mut content = String::new();
    content.push_str(timestamp);
    content.push_str(nonce);
    content.push_str(key);
    content.push_str(body);
    let mut hasher = Sha1::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}

#[tokio::test]
async fn event_sha256_signature_valid() {
    let encrypt_key = "test_sign_key";
    let timestamp = "1620000000";
    let nonce = "abc123";

    let received = Arc::new(Mutex::new(false));
    let received_clone = Arc::clone(&received);

    let dispatcher =
        EventDispatcher::new("", encrypt_key).on_event("im.message.receive_v1", move |_val| {
            let r = Arc::clone(&received_clone);
            async move {
                *r.lock().unwrap() = true;
                Ok(())
            }
        });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_sig",
            "event_type": "im.message.receive_v1",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {}
    });
    let body_bytes = serde_json::to_vec(&body).unwrap();
    let sig = compute_sha256_sig(timestamp, nonce, encrypt_key, &body_bytes);

    let headers = HashMap::from([
        (
            "X-Lark-Request-Timestamp".to_string(),
            vec![timestamp.to_string()],
        ),
        ("X-Lark-Request-Nonce".to_string(), vec![nonce.to_string()]),
        ("X-Lark-Signature".to_string(), vec![sig]),
    ]);

    let req = EventReq {
        headers,
        body: body_bytes,
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert!(*received.lock().unwrap());
}

#[tokio::test]
async fn event_sha256_signature_invalid_returns_500() {
    let encrypt_key = "test_sign_key";

    let dispatcher =
        EventDispatcher::new("", encrypt_key).on_event("test.event_v1", |_val| async { Ok(()) });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_bad_sig",
            "event_type": "test.event_v1",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {}
    });
    let body_bytes = serde_json::to_vec(&body).unwrap();

    let headers = HashMap::from([
        (
            "X-Lark-Request-Timestamp".to_string(),
            vec!["1620000000".to_string()],
        ),
        (
            "X-Lark-Request-Nonce".to_string(),
            vec!["nonce".to_string()],
        ),
        (
            "X-Lark-Signature".to_string(),
            vec!["0000000000000000000000000000000000000000000000000000000000000000".to_string()],
        ),
    ]);

    let req = EventReq {
        headers,
        body: body_bytes,
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

#[tokio::test]
async fn event_missing_signature_header_returns_500() {
    let encrypt_key = "test_sign_key";

    let dispatcher =
        EventDispatcher::new("", encrypt_key).on_event("test.event_v1", |_val| async { Ok(()) });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_no_sig",
            "event_type": "test.event_v1",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {}
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── EventDispatcher: P1 protocol (no header, event type from event.type) ──

#[tokio::test]
async fn event_p1_protocol_dispatches_by_event_type() {
    let received = Arc::new(Mutex::new(false));
    let received_clone = Arc::clone(&received);

    let dispatcher = EventDispatcher::new("", "").on_event("app_open", move |_val| {
        let r = Arc::clone(&received_clone);
        async move {
            *r.lock().unwrap() = true;
            Ok(())
        }
    });

    let body = serde_json::json!({
        "event": {
            "type": "app_open",
            "app_id": "cli_test"
        }
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert!(*received.lock().unwrap());
}

// ── CardActionHandler: SHA-1 signature verification ──

#[tokio::test]
async fn card_sha1_signature_valid() {
    let verification_token = "card_sign_key";
    let timestamp = "1620000000";
    let nonce = "xyz789";

    let received = Arc::new(Mutex::new(false));
    let received_clone = Arc::clone(&received);

    let handler =
        CardActionHandler::new_json(verification_token, "", move |_action: CardAction| {
            let r = Arc::clone(&received_clone);
            async move {
                *r.lock().unwrap() = true;
                Ok(serde_json::json!({}))
            }
        });

    let body = serde_json::json!({
        "open_id": "ou_1",
        "user_id": "u_1",
        "open_message_id": "om_1",
        "open_chat_id": "oc_1",
        "tenant_key": "tk",
        "token": "",
        "action": {},
        "host": "",
        "delivery_type": ""
    });
    let body_str = serde_json::to_string(&body).unwrap();
    let sig = compute_sha1_sig(timestamp, nonce, verification_token, &body_str);

    let headers = HashMap::from([
        (
            "X-Lark-Request-Timestamp".to_string(),
            vec![timestamp.to_string()],
        ),
        ("X-Lark-Request-Nonce".to_string(), vec![nonce.to_string()]),
        ("X-Lark-Signature".to_string(), vec![sig]),
    ]);

    let req = EventReq {
        headers,
        body: body_str.into_bytes(),
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert!(*received.lock().unwrap());
}

#[tokio::test]
async fn card_sha1_signature_invalid_returns_500() {
    let verification_token = "card_sign_key";

    let handler =
        CardActionHandler::new_json(verification_token, "", |_action: CardAction| async {
            Ok(serde_json::json!({}))
        });

    let body = serde_json::json!({
        "open_id": "ou_1",
        "user_id": "u_1",
        "open_message_id": "om_1",
        "open_chat_id": "oc_1",
        "tenant_key": "tk",
        "token": "",
        "action": {},
        "host": "",
        "delivery_type": ""
    });
    let body_bytes = serde_json::to_vec(&body).unwrap();

    let headers = HashMap::from([
        (
            "X-Lark-Request-Timestamp".to_string(),
            vec!["1620000000".to_string()],
        ),
        (
            "X-Lark-Request-Nonce".to_string(),
            vec!["nonce".to_string()],
        ),
        (
            "X-Lark-Signature".to_string(),
            vec!["0000000000000000000000000000000000000000".to_string()],
        ),
    ]);

    let req = EventReq {
        headers,
        body: body_bytes,
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

#[tokio::test]
async fn card_missing_signature_header_returns_500() {
    let verification_token = "card_sign_key";

    let handler =
        CardActionHandler::new_json(verification_token, "", |_action: CardAction| async {
            Ok(serde_json::json!({}))
        });

    let body = serde_json::json!({
        "open_id": "ou_1",
        "user_id": "u_1",
        "open_message_id": "om_1",
        "open_chat_id": "oc_1",
        "tenant_key": "tk",
        "token": "",
        "action": {},
        "host": "",
        "delivery_type": ""
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── EventReq: serde ──

#[test]
fn event_req_serde_roundtrip() {
    let req = EventReq {
        headers: HashMap::from([("X-Test".to_string(), vec!["val".to_string()])]),
        body: b"hello".to_vec(),
        request_uri: "/test".to_string(),
    };
    let json = serde_json::to_string(&req).unwrap();
    let deserialized: EventReq = serde_json::from_str(&json).unwrap();
    assert_eq!(deserialized.request_uri, "/test");
    assert_eq!(deserialized.headers.get("X-Test").unwrap(), &vec!["val"]);
}

// ── EventDispatcher: with_auto_app_ticket ──

#[tokio::test]
async fn auto_app_ticket_stores_ticket() {
    let dispatcher = EventDispatcher::new("", "")
        .skip_sign_verify()
        .with_auto_app_ticket();

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_ticket",
            "event_type": "app_ticket",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {
            "type": "app_ticket",
            "app_id": "test_app_123",
            "app_ticket": "ticket_value_abc"
        }
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
}

#[tokio::test]
async fn auto_app_ticket_empty_fields_noop() {
    let dispatcher = EventDispatcher::new("", "")
        .skip_sign_verify()
        .with_auto_app_ticket();

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_ticket2",
            "event_type": "app_ticket",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {
            "type": "app_ticket",
            "app_id": "",
            "app_ticket": ""
        }
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
}

// ── EventDispatcher: no handler returns 200 with message ──

#[tokio::test]
async fn event_no_handler_returns_200() {
    let dispatcher = EventDispatcher::new("", "").skip_sign_verify();

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_noop",
            "event_type": "unknown.event_v1",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {}
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert!(parsed["msg"].as_str().unwrap().contains("no handler"));
}

// ── CardActionHandler: invalid utf8 body returns 500 ──

#[tokio::test]
async fn card_handler_invalid_utf8_returns_500() {
    let handler = CardActionHandler::new_json("", "", |_action: CardAction| async {
        Ok(serde_json::json!({}))
    });
    let req = EventReq {
        headers: Default::default(),
        body: vec![0xFF, 0xFE],
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── CardActionHandler: invalid json body returns 500 ──

#[tokio::test]
async fn card_handler_invalid_json_returns_500() {
    let handler = CardActionHandler::new_json("", "", |_action: CardAction| async {
        Ok(serde_json::json!({}))
    });
    let req = EventReq {
        headers: Default::default(),
        body: b"not json".to_vec(),
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── CardActionHandler: handler error returns 500 ──

#[tokio::test]
async fn card_handler_error_returns_500() {
    let handler = CardActionHandler::new_json("", "", |_action: CardAction| async {
        Err::<larksuite_oapi_sdk_rs::JsonValue, _>(larksuite_oapi_sdk_rs::error::LarkError::Event(
            larksuite_oapi_sdk_rs::EventError::Handler,
        ))
    })
    .skip_sign_verify();

    let body = serde_json::json!({
        "open_id": "ou_1",
        "user_id": "u_1",
        "open_message_id": "om_1",
        "open_chat_id": "oc_1",
        "tenant_key": "tk",
        "token": "",
        "action": {},
        "host": "",
        "delivery_type": ""
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── EventDispatcher: encrypted body with decrypt error ──

#[tokio::test]
async fn event_encrypted_body_decrypt_error_returns_500() {
    let dispatcher = EventDispatcher::new("", "some_key");
    let body = serde_json::json!({ "encrypt": "!!!invalid-base64!!!" });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 500);
}

// ── EventDispatcher: on_customized_event ──

#[tokio::test]
async fn customized_event_handler_receives_full_req() {
    let captured_uri = Arc::new(Mutex::new(String::new()));
    let captured_header = Arc::new(Mutex::new(None));

    let uri_clone = captured_uri.clone();
    let header_clone = captured_header.clone();

    let dispatcher = EventDispatcher::new("", "")
        .skip_sign_verify()
        .on_customized_event(
            "im.message.receive_v1",
            move |req: EventReq, body: larksuite_oapi_sdk_rs::event::EventV2Body| {
                let uri = uri_clone.clone();
                let hdr = header_clone.clone();
                async move {
                    *uri.lock().unwrap() = req.request_uri.clone();
                    *hdr.lock().unwrap() = body.header;
                    Ok(())
                }
            },
        );

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_123",
            "event_type": "im.message.receive_v1",
            "app_id": "cli_test",
            "tenant_key": "tk",
            "create_time": "1234567890",
            "token": ""
        },
        "event": {
            "message": { "message_id": "om_abc" }
        }
    });

    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook/event".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert_eq!(&*captured_uri.lock().unwrap(), "/webhook/event");
    let hdr = captured_header.lock().unwrap();
    assert_eq!(hdr.as_ref().unwrap().event_id, "ev_123");
    assert_eq!(hdr.as_ref().unwrap().app_id, "cli_test");
}

// ── EventReq::request_id ──

#[test]
fn event_req_request_id_from_logid() {
    let req = EventReq {
        headers: HashMap::from([("X-Tt-Logid".to_string(), vec!["log-abc-123".to_string()])]),
        body: vec![],
        request_uri: String::new(),
    };
    assert_eq!(req.request_id(), "log-abc-123");
}

#[test]
fn event_req_request_id_falls_back_to_request_id() {
    let req = EventReq {
        headers: HashMap::from([("X-Request-Id".to_string(), vec!["req-456".to_string()])]),
        body: vec![],
        request_uri: String::new(),
    };
    assert_eq!(req.request_id(), "req-456");
}

#[test]
fn event_req_request_id_empty_when_no_headers() {
    let req = EventReq {
        headers: HashMap::new(),
        body: vec![],
        request_uri: String::new(),
    };
    assert_eq!(req.request_id(), "");
}

// ── CardAction.req populated by handler ──

#[tokio::test]
async fn card_action_receives_event_req() {
    let captured_uri = Arc::new(Mutex::new(String::new()));
    let captured_id = Arc::new(Mutex::new(String::new()));
    let uri_clone = captured_uri.clone();
    let id_clone = captured_id.clone();

    let handler = CardActionHandler::new_json("", "", move |action: CardAction| {
        let uri = uri_clone.clone();
        let id = id_clone.clone();
        async move {
            if let Some(ref req) = action.req {
                *uri.lock().unwrap() = req.request_uri.clone();
                *id.lock().unwrap() = req.request_id().to_string();
            }
            Ok(serde_json::json!({ "ok": true }))
        }
    })
    .skip_sign_verify();

    let body = serde_json::json!({
        "open_id": "ou_1",
        "action": { "tag": "button" }
    });
    let req = EventReq {
        headers: HashMap::from([("X-Tt-Logid".to_string(), vec!["log-xyz".to_string()])]),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/card/action".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert_eq!(&*captured_uri.lock().unwrap(), "/card/action");
    assert_eq!(&*captured_id.lock().unwrap(), "log-xyz");
}

// ── CardAction.timezone field ──

#[tokio::test]
async fn card_action_timezone_field() {
    let captured_tz = Arc::new(Mutex::new(String::new()));
    let tz_clone = captured_tz.clone();

    let handler = CardActionHandler::new_json("", "", move |action: CardAction| {
        let tz = tz_clone.clone();
        async move {
            let trigger = action.into_trigger();
            *tz.lock().unwrap() = trigger.legacy_timezone.unwrap();
            assert_eq!(trigger.action.as_ref().unwrap().timezone()?, Some("UTC"));
            Ok(serde_json::json!({}))
        }
    })
    .skip_sign_verify();

    let body = serde_json::json!({
        "open_id": "ou_1",
        "timezone": "Asia/Shanghai",
        "action": {"timezone":"UTC"}
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: String::new(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert_eq!(&*captured_tz.lock().unwrap(), "Asia/Shanghai");
}

// ── CardActionHandler::new_custom with CustomResp ──

#[tokio::test]
async fn card_handler_custom_resp_status_and_body() {
    let handler = CardActionHandler::new_custom("", "", |_action: CardAction| async {
        Ok(CardHandlerResult::Custom(CustomResp {
            status_code: 202,
            body: std::collections::BTreeMap::from([(
                "toast".to_string(),
                serde_json::json!({ "content": "Updated!" }).into(),
            )]),
        }))
    })
    .skip_sign_verify();

    let body = serde_json::json!({
        "open_id": "ou_1",
        "action": { "tag": "button" }
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: String::new(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 202);
    let resp_body: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(resp_body["toast"]["content"], "Updated!");
}

#[tokio::test]
async fn card_handler_custom_resp_zero_status_defaults_to_200() {
    let handler = CardActionHandler::new_custom("", "", |_action: CardAction| async {
        Ok(CardHandlerResult::Custom(CustomResp {
            status_code: 0,
            body: std::collections::BTreeMap::from([(
                "msg".to_string(),
                serde_json::json!("ok").into(),
            )]),
        }))
    })
    .skip_sign_verify();

    let body = serde_json::json!({ "open_id": "ou_1", "action": {} });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: String::new(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 200);
}

#[tokio::test]
async fn card_handler_custom_json_variant() {
    let handler = CardActionHandler::new_custom("", "", |_action: CardAction| async {
        Ok(CardHandlerResult::Json(
            serde_json::json!({ "card": "data" }).into(),
        ))
    })
    .skip_sign_verify();

    let body = serde_json::json!({ "open_id": "ou_1", "action": {} });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: String::new(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 200);
    let resp_body: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(resp_body["card"], "data");
}

// ── EventDispatcher: parse_req and decrypt_event ──

#[test]
fn parse_req_returns_raw_body_when_no_encrypt_key() {
    let dispatcher = EventDispatcher::new("", "");
    let body = r#"{"schema":"2.0","event":{}}"#;
    let req = EventReq {
        headers: Default::default(),
        body: body.as_bytes().to_vec(),
        request_uri: String::new(),
    };
    let result = dispatcher.parse_req(&req).unwrap();
    assert_eq!(result, body);
}

#[test]
fn parse_req_extracts_encrypt_field_when_present() {
    let dispatcher = EventDispatcher::new("", "some_key");
    let body = serde_json::json!({ "encrypt": "cipher_text_here" });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: String::new(),
    };
    let result = dispatcher.parse_req(&req).unwrap();
    assert_eq!(result, "cipher_text_here");
}

#[test]
fn parse_req_returns_raw_when_no_encrypt_field() {
    let dispatcher = EventDispatcher::new("", "some_key");
    let body = r#"{"schema":"2.0","event":{}}"#;
    let req = EventReq {
        headers: Default::default(),
        body: body.as_bytes().to_vec(),
        request_uri: String::new(),
    };
    let result = dispatcher.parse_req(&req).unwrap();
    assert_eq!(result, body);
}

#[test]
fn decrypt_event_passthrough_when_no_encrypt_key() {
    let dispatcher = EventDispatcher::new("", "");
    let result = dispatcher.decrypt_event("plaintext_data").unwrap();
    assert_eq!(result, "plaintext_data");
}

#[test]
fn parse_req_then_decrypt_event_roundtrip() {
    use larksuite_oapi_sdk_rs::crypto::event_encrypt;

    let encrypt_key = "roundtrip_test_key";
    let inner = r#"{"schema":"2.0","header":{"event_type":"test"},"event":{}}"#;
    let encrypted = event_encrypt(encrypt_key, inner).unwrap();
    let outer = serde_json::json!({ "encrypt": encrypted });

    let dispatcher = EventDispatcher::new("", encrypt_key);
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&outer).unwrap(),
        request_uri: String::new(),
    };

    let cipher = dispatcher.parse_req(&req).unwrap();
    let decrypted = dispatcher.decrypt_event(&cipher).unwrap();
    assert_eq!(decrypted, inner);
}

// ── CardActionHandler: signature uses verification_token not encrypt_key ──

#[tokio::test]
async fn card_signature_uses_verification_token() {
    let verification_token = "my_verify_token";
    let timestamp = "1620000000";
    let nonce = "test_nonce";

    let received = Arc::new(Mutex::new(false));
    let received_clone = Arc::clone(&received);

    let handler = CardActionHandler::new_json(
        verification_token,
        "some_encrypt_key",
        move |_action: CardAction| {
            let r = Arc::clone(&received_clone);
            async move {
                *r.lock().unwrap() = true;
                Ok(serde_json::json!({}))
            }
        },
    );

    let body = serde_json::json!({
        "open_id": "ou_1",
        "action": {}
    });
    let body_str = serde_json::to_string(&body).unwrap();
    let sig = compute_sha1_sig(timestamp, nonce, verification_token, &body_str);

    let headers = HashMap::from([
        (
            "X-Lark-Request-Timestamp".to_string(),
            vec![timestamp.to_string()],
        ),
        ("X-Lark-Request-Nonce".to_string(), vec![nonce.to_string()]),
        ("X-Lark-Signature".to_string(), vec![sig]),
    ]);

    let req = EventReq {
        headers,
        body: body_str.into_bytes(),
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert!(*received.lock().unwrap());
}

#[tokio::test]
async fn card_empty_verification_token_skips_signature() {
    let received = Arc::new(Mutex::new(false));
    let received_clone = Arc::clone(&received);

    let handler =
        CardActionHandler::new_json("", "some_encrypt_key", move |_action: CardAction| {
            let r = Arc::clone(&received_clone);
            async move {
                *r.lock().unwrap() = true;
                Ok(serde_json::json!({}))
            }
        });

    let body = serde_json::json!({
        "open_id": "ou_1",
        "action": {}
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/card".to_string(),
    };
    let resp = handler.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert!(*received.lock().unwrap());
}

// ── EventDispatcher: on_card_action_trigger ──

#[tokio::test]
async fn on_card_action_trigger_dispatches_typed() {
    let dispatcher = EventDispatcher::new("", "")
        .skip_sign_verify()
        .on_card_action_trigger(|req| async move {
            assert_eq!(req.action.as_ref().unwrap().tag()?, Some("button"));
            assert_eq!(req.event_id.as_deref(), Some("ev_trigger"));
            assert_eq!(req.app_tenant_key.as_deref(), Some("t1"));
            assert!(req.legacy_timezone.is_none());
            Ok(CardActionTriggerResponse {
                toast: Some(Toast::new("Done!")?.level(ToastLevel::Success)),
                card: None,
            })
        });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_trigger",
            "event_type": "card.action.trigger",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {
            "action": { "tag": "button", "value": {} },
            "token": "tok",
            "host": "lark",
            "delivery_type": "push",
            "event_id":"untrusted",
            "app_tenant_key":"untrusted",
            "legacy_timezone":"untrusted"
        }
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: String::new(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(parsed["toast"]["type"], "success");
    assert_eq!(parsed["toast"]["content"], "Done!");
}

#[tokio::test]
async fn on_card_action_trigger_rejects_malformed_payload() {
    let called = Arc::new(Mutex::new(false));
    let called_clone = Arc::clone(&called);
    let dispatcher = EventDispatcher::new("", "")
        .skip_sign_verify()
        .on_card_action_trigger(move |_req| {
            let called = Arc::clone(&called_clone);
            async move {
                *called.lock().unwrap() = true;
                Ok(CardActionTriggerResponse::default())
            }
        });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_trigger_bad",
            "event_type": "card.action.trigger",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {
            "action": 1,
            "token": "tok"
        }
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: String::new(),
    };
    let resp = dispatcher.handle(req).await;

    assert_eq!(resp.status_code, 500);
    assert!(!*called.lock().unwrap());
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert!(
        parsed["msg"]
            .as_str()
            .unwrap()
            .contains("failed to deserialize callback payload")
    );
}

// ── EventDispatcher: on_url_preview_get ──

#[tokio::test]
async fn on_url_preview_get_dispatches_typed() {
    use larksuite_oapi_sdk_rs::event::{InlinePreview, URLPreviewGetResponse};

    let dispatcher = EventDispatcher::new("", "")
        .skip_sign_verify()
        .on_url_preview_get(|req| async move {
            assert_eq!(
                req.context.as_ref().unwrap().url.as_deref(),
                Some("https://example.com")
            );
            Ok(URLPreviewGetResponse {
                inline: Some(InlinePreview {
                    title: Some("Example".to_string()),
                    i18n_title: None,
                    image_key: Some("img_key".parse().unwrap()),
                    url: None,
                }),
                card: None,
            })
        });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_preview",
            "event_type": "url.preview.get",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {
            "host": "lark",
            "context": {
                "url": "https://example.com",
                "preview_token": "ptok",
                "open_message_id": "om_1",
                "open_chat_id": "oc_1"
            }
        }
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: String::new(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(parsed["inline"]["title"], "Example");
    assert_eq!(parsed["inline"]["image_key"], "img_key");
}

#[tokio::test]
async fn on_url_preview_get_rejects_malformed_payload() {
    use larksuite_oapi_sdk_rs::event::URLPreviewGetResponse;

    let called = Arc::new(Mutex::new(false));
    let called_clone = Arc::clone(&called);
    let dispatcher = EventDispatcher::new("", "")
        .skip_sign_verify()
        .on_url_preview_get(move |_req| {
            let called = Arc::clone(&called_clone);
            async move {
                *called.lock().unwrap() = true;
                Ok(URLPreviewGetResponse::default())
            }
        });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_preview_bad",
            "event_type": "url.preview.get",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {
            "host": "lark",
            "context": 1
        }
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: String::new(),
    };
    let resp = dispatcher.handle(req).await;

    assert_eq!(resp.status_code, 500);
    assert!(!*called.lock().unwrap());
    let parsed: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
    assert!(
        parsed["msg"]
            .as_str()
            .unwrap()
            .contains("failed to deserialize callback payload")
    );
}

// ── Toast builder with ToastI18n ──

#[test]
fn toast_new_and_i18n() {
    let toast = Toast::new("Operation complete")
        .unwrap()
        .level(ToastLevel::Success)
        .i18n(ToastI18n {
            zh_cn: Some("操作完成".to_string()),
            en_us: Some("Operation complete".to_string()),
            ja_jp: Some("操作完了".to_string()),
            ..Default::default()
        })
        .unwrap();

    let json = serde_json::to_value(&toast).unwrap();
    assert_eq!(json["type"], "success");
    assert_eq!(json["content"], "Operation complete");
    assert_eq!(json["i18n"]["zh_cn"], "操作完成");
    assert_eq!(json["i18n"]["en_us"], "Operation complete");
    assert_eq!(json["i18n"]["ja_jp"], "操作完了");
    assert!(json["i18n"].get("ko_kr").is_none());
}

#[test]
fn toast_i18n_serde_roundtrip() {
    let i18n = ToastI18n {
        zh_cn: Some("你好".to_string()),
        en_us: Some("Hello".to_string()),
        ..Default::default()
    };
    let json = serde_json::to_string(&i18n).unwrap();
    let parsed: ToastI18n = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed.zh_cn.as_deref(), Some("你好"));
    assert_eq!(parsed.en_us.as_deref(), Some("Hello"));
    assert!(parsed.ko_kr.is_none());
}

#[test]
fn toast_i18n_maps_all_supported_locales() {
    let toast = Toast::localized(ToastI18n {
        zh_cn: Some("zh_cn".to_string()),
        en_us: Some("en_us".to_string()),
        ja_jp: Some("ja_jp".to_string()),
        zh_hk: Some("zh_hk".to_string()),
        zh_tw: Some("zh_tw".to_string()),
        id_id: Some("id_id".to_string()),
        vi_vn: Some("vi_vn".to_string()),
        th_th: Some("th_th".to_string()),
        pt_br: Some("pt_br".to_string()),
        es_es: Some("es_es".to_string()),
        ko_kr: Some("ko_kr".to_string()),
        de_de: Some("de_de".to_string()),
        fr_fr: Some("fr_fr".to_string()),
        it_it: Some("it_it".to_string()),
        ru_ru: Some("ru_ru".to_string()),
        ms_my: Some("ms_my".to_string()),
    })
    .unwrap();

    let json = serde_json::to_value(toast).unwrap();
    let i18n = json["i18n"].as_object().unwrap();
    let locales = [
        "zh_cn", "en_us", "ja_jp", "zh_hk", "zh_tw", "id_id", "vi_vn", "th_th", "pt_br", "es_es",
        "ko_kr", "de_de", "fr_fr", "it_it", "ru_ru", "ms_my",
    ];

    assert_eq!(i18n.len(), locales.len());
    for locale in locales {
        assert_eq!(i18n[locale], locale);
    }
}

// ── AppTicketEvent typed handler ──

#[tokio::test]
async fn on_app_ticket_event_dispatches_typed() {
    use larksuite_oapi_sdk_rs::events::p1::AppTicketEvent;

    let captured_ticket = Arc::new(Mutex::new(String::new()));
    let captured_app_id = Arc::new(Mutex::new(String::new()));
    let ticket_clone = captured_ticket.clone();
    let app_clone = captured_app_id.clone();

    let dispatcher = EventDispatcher::new("", "")
        .skip_sign_verify()
        .on_app_ticket_event(move |evt: AppTicketEvent| {
            let t = ticket_clone.clone();
            let a = app_clone.clone();
            async move {
                *t.lock().unwrap() = evt.app_ticket.clone();
                *a.lock().unwrap() = evt.app_id.clone();
                Ok(())
            }
        });

    let body = serde_json::json!({
        "schema": "2.0",
        "header": {
            "event_id": "ev_ticket_typed",
            "event_type": "app_ticket",
            "app_id": "cli_test",
            "tenant_key": "t1",
            "create_time": "0"
        },
        "event": {
            "type": "app_ticket",
            "app_id": "my_app_id",
            "app_ticket": "ticket_xyz_123"
        }
    });
    let req = EventReq {
        headers: Default::default(),
        body: serde_json::to_vec(&body).unwrap(),
        request_uri: "/webhook".to_string(),
    };
    let resp = dispatcher.handle(req).await;
    assert_eq!(resp.status_code, 200);
    assert_eq!(&*captured_ticket.lock().unwrap(), "ticket_xyz_123");
    assert_eq!(&*captured_app_id.lock().unwrap(), "my_app_id");
}

// ── Event base types ──

#[test]
fn event_v1_header_serde() {
    use larksuite_oapi_sdk_rs::event::EventV1Header;
    let json = r#"{"app_id":"app1","open_chat_id":"oc_123","open_id":"ou_456","tenant_key":"tk","type":"event_callback"}"#;
    let header: EventV1Header = serde_json::from_str(json).unwrap();
    assert_eq!(header.app_id, "app1");
    assert_eq!(header.open_chat_id, "oc_123");
    assert_eq!(header.open_id, "ou_456");
    assert_eq!(header.tenant_key, "tk");
    assert_eq!(header.event_type, "event_callback");
}

#[test]
fn event_v2_base_tenant_key() {
    use larksuite_oapi_sdk_rs::event::{EventHeader, EventV2Base};
    let mut header = EventHeader::default();
    header.tenant_key = "tenant_abc".to_string();
    let mut base = EventV2Base::default();
    base.schema = "2.0".to_string();
    base.header = Some(header);
    assert_eq!(base.tenant_key(), "tenant_abc");

    let empty = EventV2Base::default();
    assert_eq!(empty.tenant_key(), "");
}

#[test]
fn event_base_serde() {
    use larksuite_oapi_sdk_rs::event::EventBase;
    let json = r#"{"ts":"1620000000","uuid":"uuid-123","token":"tok","type":"event_callback"}"#;
    let base: EventBase = serde_json::from_str(json).unwrap();
    assert_eq!(base.ts, "1620000000");
    assert_eq!(base.uuid, "uuid-123");
    assert_eq!(base.token, "tok");
    assert_eq!(base.event_type, "event_callback");
}

fn webhook_request(body: serde_json::Value) -> http::Request<Vec<u8>> {
    http::Request::post("/hook?private-request")
        .body(serde_json::to_vec(&body).unwrap())
        .unwrap()
}

fn assert_recovered(response: http::Response<Vec<u8>>) {
    assert_eq!(response.status(), 500);
    assert_eq!(response.headers()["content-type"], "application/json");
    assert_eq!(response.body(), br#"{"msg":"Server Internal Error"}"#);
}

#[tokio::test]
async fn webhook_recovers_a_panic_before_the_event_future_is_created() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    // One subscriber covers shared callsites. Capture this test thread only.
    let owner = std::thread::current().id();
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(
                (|| LOGS.make_writer()).with_filter(move |_| std::thread::current().id() == owner),
            )
            .finish(),
    )
    .unwrap();
    let dispatcher = EventDispatcher::new("token", "").on_event("test.event", |event| {
        if event["fail"] == true {
            panic!("private-event");
        }
        async { Ok(()) }
    });
    let send = |fail| {
        let req = webhook_request(serde_json::json!({
            "schema": "2.0", "header": {"event_type":"test.event","token":"token"},
            "event": {"fail": fail}
        }));
        http_handler::event_handler(&dispatcher, req)
    };
    assert_recovered(send(true).await);
    assert_eq!(send(false).await.status(), 200);
    let dispatcher =
        EventDispatcher::new("token", "").on_card_action_trigger(|request| async move {
            let action = request.action.unwrap();
            let _: u32 = action.decode_value()?;
            Ok(larksuite_oapi_sdk_rs::CardActionTriggerResponse::acknowledge())
        });
    let request = webhook_request(serde_json::json!({
        "schema":"2.0", "header":{"event_type":"card.action.trigger","token":"token"},
        "event":{"token":"private-credential","action":{"value":"private-input"}}
    }));
    let reply = http_handler::event_handler(&dispatcher, request).await;
    assert_eq!(reply.status(), 500);
    assert!(!String::from_utf8_lossy(reply.body()).contains("private-"));
    let logs = String::from_utf8(LOGS.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("webhook handler panicked"), "{logs}");
    assert!(logs.contains("event handler failed"), "{logs}");
    assert!(!logs.contains("private-"));
}

#[tokio::test]
async fn webhook_recovers_an_interactive_callback_panic_after_suspension() {
    let dispatcher = EventDispatcher::new("token", "").on_card_action_trigger(|_| async {
        tokio::task::yield_now().await;
        panic!("private-callback");
    });
    let req = webhook_request(serde_json::json!({
        "schema":"2.0","header":{"event_type":"card.action.trigger","token":"token"},"event":{}
    }));
    assert_recovered(http_handler::event_handler(&dispatcher, req).await);
}

#[tokio::test]
async fn webhook_recovers_a_legacy_card_panic_after_suspension() {
    let cards = CardActionHandler::new_custom("", "", |_| async {
        tokio::task::yield_now().await;
        panic!("private-card");
    });
    let req = webhook_request(serde_json::json!({"action":{"tag":"button"}}));
    assert_recovered(http_handler::card_action_handler(&cards, req).await);
}

#[tokio::test]
async fn raw_card_responses_preserve_serialized_json_and_distinguish_no_update() {
    const CARD: &str = " { \"title\": \"已更新\", \"amount\": 1.00 }\n";
    let cards = CardActionHandler::new_raw("", "", |action| async move {
        Ok(
            match action
                .action
                .as_ref()
                .map(CallbackAction::tag)
                .transpose()?
                .flatten()
            {
                Some("button") => Some(CARD.to_owned()),
                Some("empty") => Some(String::new()),
                _ => None,
            },
        )
    });
    for (tag, expected) in [
        ("button", CARD),
        ("empty", ""),
        ("other", r#"{"msg":"success"}"#),
    ] {
        let req = webhook_request(serde_json::json!({"action":{"tag":tag}}));
        let response = http_handler::card_action_handler(&cards, req).await;
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["content-type"], "application/json");
        assert_eq!(response.body(), expected.as_bytes());
    }

    let typed = CardActionHandler::new_json("", "", |_| async { Ok(serde_json::json!(CARD)) });
    let req = webhook_request(serde_json::json!({"action":{}}));
    let response = http_handler::card_action_handler(&typed, req).await;
    assert_eq!(response.body(), &serde_json::to_vec(CARD).unwrap());
}

#[tokio::test]
async fn raw_card_handlers_only_run_for_authenticated_actions() {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    let cards = CardActionHandler::new_raw("token", "", move |_| {
        observed.fetch_add(1, Ordering::Relaxed);
        async { Ok(None) }
    });
    let challenge = webhook_request(serde_json::json!({
        "type":"url_verification","challenge":"abc","token":"token"
    }));
    let response = http_handler::card_action_handler(&cards, challenge).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.body(), br#"{"challenge":"abc"}"#);

    let unsigned = webhook_request(serde_json::json!({"action":{}}));
    let response = http_handler::card_action_handler(&cards, unsigned).await;
    assert_eq!(response.status(), 500);
    assert_eq!(calls.load(Ordering::Relaxed), 0);

    let body = r#"{"action":{}}"#;
    let signed = http::Request::post("/card")
        .header("X-Lark-Request-Timestamp", "1620000000")
        .header("X-Lark-Request-Nonce", "nonce")
        .header(
            "X-Lark-Signature",
            compute_sha1_sig("1620000000", "nonce", "token", body),
        )
        .body(body.as_bytes().to_vec())
        .unwrap();
    let response = http_handler::card_action_handler(&cards, signed).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.body(), br#"{"msg":"success"}"#);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn verified_card_callbacks_preserve_form_and_operator_without_logging_private_values() {
    #[derive(Deserialize)]
    #[serde(tag = "kind", rename_all = "snake_case")]
    enum Operation {
        Assign { issue: u32 },
    }
    #[derive(Deserialize)]
    struct Fields<'a> {
        assignee: &'a str,
    }

    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);
    let dispatcher = EventDispatcher::new("verified", "").on_card_action_trigger(move |request| {
        count.fetch_add(1, Ordering::Relaxed);
        async move {
            let action = request.action.as_ref().unwrap();
            let Operation::Assign { issue } = action.decode_value()?;
            let fields: Fields<'_> = action.decode_form()?;
            assert_eq!(issue, 7);
            assert_eq!(fields.assignee, "Ada");
            assert_eq!(request.event_id.as_deref(), Some("delivery"));
            assert_eq!(
                request.app_tenant_key.as_deref(),
                Some("application_tenant")
            );
            assert_eq!(
                request.operator.as_ref().unwrap().tenant_key.as_deref(),
                Some("tenant_example")
            );
            assert_eq!(request.token.as_ref().unwrap().as_str(), "callback_example");
            Ok(CardActionTriggerResponse::acknowledge()
                .toast(Toast::new("Assigned")?.level(ToastLevel::Success)))
        }
    });
    let event: serde_json::Value = serde_json::from_str(include_str!(
        "fixtures/card_protocol/card_callbacks/action_form.json"
    ))
    .unwrap();
    let send = |token: &str, event: &serde_json::Value| {
        let req = webhook_request(serde_json::json!({
            "schema":"2.0",
            "header":{"event_type":"card.action.trigger", "event_id":"delivery", "tenant_key":"application_tenant", "token":token},
            "event": event,
        }));
        http_handler::event_handler(&dispatcher, req)
    };
    let rejected = send("callback_example", &event).await;
    assert_eq!(rejected.status(), 500);
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    let response = send("verified", &event).await;
    assert_eq!(response.status(), 200);
    let body: serde_json::Value = serde_json::from_slice(response.body()).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"toast":{"type":"success","content":"Assigned"}})
    );

    let mut invalid = event.clone();
    invalid["action"]["value"]["kind"] = serde_json::json!("PRIVATE_PAYLOAD");
    let response = send("verified", &invalid).await;
    assert_eq!(response.status(), 500);
    assert!(!String::from_utf8_lossy(response.body()).contains("PRIVATE_PAYLOAD"));
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn signed_legacy_callbacks_decode_string_values_and_respond_with_a_flat_card() {
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&calls);
    let cards = CardActionHandler::new("verification", "", move |legacy| {
        observed.fetch_add(1, Ordering::Relaxed);
        async move {
            let action = legacy.action.as_ref().unwrap();
            assert_eq!(action.decode_value::<&str>()?, r#"{"kind":"assign"}"#);
            assert_eq!(
                action.decode_form::<serde_json::Value>()?,
                serde_json::json!({})
            );
            let document = CardDocument::new(
                Card::new().element(Element::Markdown(Markdown::new("Assigned"))),
            )
            .unwrap();
            Ok(LegacyCardActionResponse::acknowledge()
                .raw(&document)
                .toast(Toast::new("Updated")?))
        }
    });
    let body = include_str!("fixtures/card_protocol/card_callbacks/legacy_action.json");
    for (key, expected) in [("wrong", 500), ("verification", 200)] {
        let request = http::Request::post("/card")
            .header("X-Lark-Request-Timestamp", "1620000000")
            .header("X-Lark-Request-Nonce", "nonce")
            .header(
                "X-Lark-Signature",
                compute_sha1_sig("1620000000", "nonce", key, body),
            )
            .body(body.as_bytes().to_vec())
            .unwrap();
        let response = http_handler::card_action_handler(&cards, request).await;
        assert_eq!(response.status(), expected);
        if expected == 200 {
            let expected: serde_json::Value = serde_json::from_str(include_str!(
                "fixtures/card_protocol/card_callbacks/legacy_raw.json"
            ))
            .unwrap();
            let actual: serde_json::Value = serde_json::from_slice(response.body()).unwrap();
            assert_eq!(actual, expected);
        }
    }
    assert_eq!(calls.load(Ordering::Relaxed), 1);
}

#[tokio::test(start_paused = true)]
async fn card_callbacks_cancel_slow_handlers_without_timing_out_ordinary_events() {
    let dispatcher = EventDispatcher::new("verified", "")
        .on_card_action_trigger(|_| async {
            sleep(Duration::from_secs(10)).await;
            Ok(CardActionTriggerResponse::acknowledge())
        })
        .on_event("app.slow", |_| async {
            sleep(Duration::from_secs(4)).await;
            Ok(())
        });
    for (kind, seconds, expected) in [("card.action.trigger", 3, 500), ("app.slow", 4, 200)] {
        let now = Instant::now();
        let response = http_handler::event_handler(
            &dispatcher,
            webhook_request(serde_json::json!({
                "schema":"2.0", "header":{"event_type":kind,"token":"verified"}, "event":{}
            })),
        )
        .await;
        assert_eq!(response.status(), expected);
        assert_eq!(now.elapsed(), Duration::from_secs(seconds));
    }

    let legacy = CardActionHandler::new("", "", |_| async {
        std::future::pending::<()>().await;
        Ok(LegacyCardActionResponse::acknowledge())
    });
    let now = Instant::now();
    let response = http_handler::card_action_handler(
        &legacy,
        webhook_request(serde_json::json!({"action":{}})),
    )
    .await;
    assert_eq!(response.status(), 500);
    assert_eq!(now.elapsed(), Duration::from_secs(3));
}

#[tokio::test]
async fn failed_replacement_binding_never_becomes_an_empty_success() {
    struct BrokenBindings;
    impl serde::Serialize for BrokenBindings {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("PRIVATE_BINDING"))
        }
    }

    let dispatcher = EventDispatcher::new("verification", "").on_card_action_trigger(|_| async {
        let template = TemplateMessage::with_variables("tpl".parse()?, BrokenBindings)?;
        Ok(CardActionTriggerResponse::acknowledge().replace(CallbackCard::template(template)))
    });
    let request = webhook_request(serde_json::json!({
        "schema":"2.0", "header":{"event_type":"card.action.trigger","token":"verification"},
        "event":{"token":"PRIVATE_CREDENTIAL", "action":{"value":"PRIVATE_INPUT"}}
    }));
    let modern = http_handler::event_handler(&dispatcher, request).await;
    let legacy = CardActionHandler::new("", "", |_| async {
        let template = TemplateMessage::with_variables("tpl".parse()?, BrokenBindings)?;
        Ok(LegacyCardActionResponse::acknowledge().template(template))
    });
    let request = webhook_request(serde_json::json!({"action":{}}));
    let flat = http_handler::card_action_handler(&legacy, request).await;
    for response in [modern, flat] {
        assert_eq!(response.status(), 500);
        let body = String::from_utf8(response.into_body()).unwrap();
        assert!(!body.contains("PRIVATE_"));
        assert!(!body.contains("toast"));
        assert!(!body.contains("success"));
    }
}
