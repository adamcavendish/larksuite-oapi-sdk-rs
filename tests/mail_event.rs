mod common;

use larksuite_oapi_sdk_rs::events::mail::P2UserMailboxEventMessageReceivedV1;
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::json;

use common::{check, http_response, http_response_with_headers, mock_server_with_requests};

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_retries(3)
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("user".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn mail_event_writes_send_the_numeric_event_type_and_status_has_no_body() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0}"#),
        http_response(200, r#"{"code":0,"data":{"event_types":[1,42]}}"#),
        http_response(200, r#"{"code":0,"data":{}}"#),
    ])
    .await;
    let client = client(addr);
    let events = client.mail().user_mailbox_event;
    let option = user();
    events.subscribe("me", &option).await.unwrap();
    let status = events
        .subscription("a/中%2F@example.com", &option)
        .await
        .unwrap();
    assert_eq!(status.data.unwrap().event_types, [1, 42]);
    events
        .unsubscribe("alice+sdk@example.com", &option)
        .await
        .unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "POST /open-apis/mail/v1/user_mailboxes/me/event/subscribe",
        "user",
        Some(json!({"event_type": 1})),
    );
    check(
        &requests[1],
        "GET /open-apis/mail/v1/user_mailboxes/a%2F%E4%B8%AD%252F@example.com/event/subscription",
        "user",
        None,
    );
    check(
        &requests[2],
        "POST /open-apis/mail/v1/user_mailboxes/alice+sdk@example.com/event/unsubscribe",
        "user",
        Some(json!({"event_type": 1})),
    );
    for request in [&requests[0], &requests[2]] {
        assert!(request.contains("content-type: application/json"));
    }
    server.abort();
}

async fn assert_rejected(client: &LarkClient, mailbox: &str, option: &RequestOption) {
    let events = client.mail().user_mailbox_event;
    for error in [
        events.subscribe(mailbox, option).await.unwrap_err(),
        events.subscription(mailbox, option).await.unwrap_err(),
        events.unsubscribe(mailbox, option).await.unwrap_err(),
    ] {
        assert!(matches!(error, LarkError::IllegalParam(_)));
    }
}

#[tokio::test]
async fn mail_events_reject_invalid_mailboxes_and_credentials_before_io() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0}"#)]).await;
    let client = client(addr);
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    for mailbox in ["", " ", ".", ".."] {
        assert_rejected(&client, mailbox, &user()).await;
    }
    for option in [
        RequestOption::default(),
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..Default::default()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
        RequestOption {
            headers: Some(headers.clone()),
            ..user()
        },
    ] {
        assert_rejected(&client, "me", &option).await;
    }
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    assert_rejected(&overridden, "me", &user()).await;
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn mail_event_writes_do_not_replay_on_failure() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response_with_headers(307, "Location: /redirect\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"expired","data":false}"#),
    ])
    .await;
    let client = client(addr);
    let events = client.mail().user_mailbox_event;
    let option = user();
    assert!(matches!(
        events.subscribe("me", &option).await,
        Err(LarkError::ServerTimeout(_))
    ));
    assert!(
        matches!(events.unsubscribe("me", &option).await, Err(LarkError::Http(aioduct::Error::Status(code))) if code == 307)
    );
    assert!(
        matches!(events.subscribe("me", &option).await, Err(LarkError::Api(err)) if err.code == 99991663)
    );
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[test]
fn mail_message_received_event_is_typed() {
    let event: P2UserMailboxEventMessageReceivedV1 = serde_json::from_value(serde_json::json!({
        "mail_address": "ada@example.test",
        "message_id": "message_1",
        "mailbox_type": 1,
        "subscriber": {
            "user_ids": [
                { "open_id": "ou_1" },
                { "user_id": "user_2" },
                { "union_id": "on_3" }
            ]
        }
    }))
    .unwrap();

    let subscribers = &event.subscriber.as_ref().unwrap().user_ids;
    assert_eq!(event.mail_address.as_deref(), Some("ada@example.test"));
    assert_eq!(event.message_id.as_deref(), Some("message_1"));
    assert_eq!(event.mailbox_type, Some(1));
    assert_eq!(subscribers[0].open_id(), Some("ou_1"));
    assert_eq!(subscribers[1].user_id(), Some("user_2"));
    assert_eq!(subscribers[2].union_id(), Some("on_3"));
}

#[test]
fn mail_message_received_event_accepts_empty_and_null_payloads() {
    let empty: P2UserMailboxEventMessageReceivedV1 =
        serde_json::from_value(serde_json::json!({})).unwrap();
    assert!(empty.mail_address.is_none());
    assert!(empty.subscriber.is_none());

    let null_subscriber: P2UserMailboxEventMessageReceivedV1 =
        serde_json::from_value(serde_json::json!({
            "subscriber": null
        }))
        .unwrap();
    assert!(null_subscriber.subscriber.is_none());
}
