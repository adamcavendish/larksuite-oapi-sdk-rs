mod common;

use std::sync::Mutex;

use larksuite_oapi_sdk_rs::events::mail::P2UserMailboxEventMessageReceivedV1;
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::go_compatibility::GoCompatibilityEndpoint;
use larksuite_oapi_sdk_rs::service::mail::{
    BatchGetUserMailboxMessageReqBody, GetUserMailboxMessageQuery, ListUserMailboxMessageQuery,
    MailAttachmentDownloadFailure, MailBodyDecodeFailure, MailMessageFormat, Message,
    SearchUserMailboxQuery, SendUserMailboxMessageReqBody,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};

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
    let messages = client.mail().user_mailbox_message;
    for error in [
        messages
            .send(mailbox, &SendUserMailboxMessageReqBody::default(), option)
            .await
            .unwrap_err(),
        messages
            .send_status(mailbox, "message", option)
            .await
            .unwrap_err(),
        events.subscribe(mailbox, option).await.unwrap_err(),
        events.subscription(mailbox, option).await.unwrap_err(),
        events.unsubscribe(mailbox, option).await.unwrap_err(),
    ] {
        assert!(matches!(error, LarkError::IllegalParam(_)));
    }
}

#[tokio::test]
async fn user_only_mail_operations_reject_invalid_mailboxes_and_credentials_before_io() {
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
        assert!(matches!(
            client
                .mail()
                .user_mailbox_message
                .send_status("me", mailbox, &user())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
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

fn tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn mail_lists_ids_and_reads_formats_without_reordering_or_filling_partial_batches() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":["a","b","c"],"has_more":true,"page_token":"next"})),
        success(
            json!({"messages":[{"message_id":"c","body_preview":"8J-agA=="},{"message_id":"a"}]}),
        ),
        success(json!({"message":{"message_id":"a","body_plain_text":"6YKu5Lu28J-TqA"}})),
        success(json!({"items":[]})),
        success(json!({"message":{"body_html":"PHA-SGk8L3A-"}})),
        success(json!({"messages":[]})),
    ])
    .await;
    let client = client(addr);
    let messages = client.mail().user_mailbox_message;
    let list = messages
        .list_by_query(
            &ListUserMailboxMessageQuery::new("me")
                .label_id("FLAGGED")
                .only_unread(false)
                .page(PageQuery::new().page_size(20).page_token("x+/=")),
            &user(),
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(list.items, ["a", "b", "c"]);
    assert_eq!(list.page_token.as_deref(), Some("next"));
    let batch = messages
        .batch_get(
            "a+sdk@example.com",
            &BatchGetUserMailboxMessageReqBody::new(&["a", "b", "c"])
                .format(MailMessageFormat::Metadata),
            &tenant(),
        )
        .await
        .unwrap()
        .data
        .unwrap()
        .messages;
    assert_eq!(batch.len(), 2);
    assert_eq!(batch[0].message_id.as_deref(), Some("c"));
    assert_eq!(batch[1].message_id.as_deref(), Some("a"));
    assert_eq!(
        batch[0].decode_body_preview().unwrap().as_deref(),
        Some("🚀")
    );
    assert!(batch[0].decode_body_plain_text().unwrap().is_none());

    let message = messages
        .get_by_query(
            &GetUserMailboxMessageQuery::new("a/中%2F@example.com", "id/%")
                .format(MailMessageFormat::PlainTextFull),
            &tenant(),
        )
        .await
        .unwrap()
        .data
        .unwrap()
        .message
        .unwrap();
    assert_eq!(
        message.decode_body_plain_text().unwrap().as_deref(),
        Some("邮件📨")
    );
    assert_eq!(message.body_plain_text.as_deref(), Some("6YKu5Lu28J-TqA"));
    messages
        .list("me", None, None, Some("INBOX"), None, &user())
        .await
        .unwrap();
    let message = messages
        .get("me", "a", &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .message
        .unwrap();
    assert_eq!(
        message.decode_body_html().unwrap().as_deref(),
        Some("<p>Hi</p>")
    );
    messages
        .batch_get(
            "me",
            &BatchGetUserMailboxMessageReqBody::new(&["a"]),
            &user(),
        )
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    check(
        &requests[0],
        "GET /open-apis/mail/v1/user_mailboxes/me/messages?label_id=FLAGGED&only_unread=false&page_size=20&page_token=x%2B%2F%3D",
        "user",
        None,
    );
    check(
        &requests[1],
        "POST /open-apis/mail/v1/user_mailboxes/a+sdk@example.com/messages/batch_get",
        "tenant",
        Some(json!({"message_ids":["a","b","c"],"format":"metadata"})),
    );
    check(
        &requests[2],
        "GET /open-apis/mail/v1/user_mailboxes/a%2F%E4%B8%AD%252F@example.com/messages/id%2F%25?format=plain_text_full",
        "tenant",
        None,
    );
    check(
        &requests[3],
        "GET /open-apis/mail/v1/user_mailboxes/me/messages?folder_id=INBOX",
        "user",
        None,
    );
    check(
        &requests[4],
        "GET /open-apis/mail/v1/user_mailboxes/me/messages/a",
        "user",
        None,
    );
    check(
        &requests[5],
        "POST /open-apis/mail/v1/user_mailboxes/me/messages/batch_get",
        "user",
        Some(json!({"message_ids":["a"]})),
    );
    server.abort();
}

#[test]
fn mail_body_decoding_preserves_empty_text_and_reports_only_the_encoding_failure() {
    let mut message = Message::default();
    assert!(message.decode_body_preview().unwrap().is_none());
    message.body_preview = Some(String::new());
    assert_eq!(message.decode_body_preview().unwrap().as_deref(), Some(""));
    for (value, expected) in [
        ("!private", MailBodyDecodeFailure::InvalidByte(0)),
        ("x", MailBodyDecodeFailure::InvalidLength(1)),
        ("AB", MailBodyDecodeFailure::InvalidLastSymbol(1)),
        ("YQ=", MailBodyDecodeFailure::InvalidPadding),
        ("_w", MailBodyDecodeFailure::InvalidUtf8(0)),
    ] {
        message.body_html = Some(value.to_owned());
        let err = message.decode_body_html().unwrap_err();
        assert!(!format!("{err:?} {err}").contains("private"));
        assert_eq!(err.mail_body_decode_failure(), Some(&expected));
        let LarkError::MailBodyDecode { field, reason } = err else {
            panic!("expected decoding error")
        };
        assert_eq!(field, "body_html");
        assert_eq!(reason, expected);
        assert_eq!(reason.clone(), reason);
    }
    assert_ne!(
        MailBodyDecodeFailure::InvalidByte(0),
        MailBodyDecodeFailure::InvalidLastSymbol(0)
    );
}

#[tokio::test]
async fn mail_search_keeps_filters_notices_and_distinct_ids_across_empty_pages_and_retry() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[],"has_more":true,"notice":"truncated","page_token":"x+/="})),
        http_response(200, r#"{"code":6007,"msg":"rejected","data":false}"#),
        success(json!({"items":[{"id":"hit","display_info":"<h>report</h>","meta_data":{
            "message_biz_id":"msg","thread_id":"t","title":"report","create_time":"2026-01-01T00:00:00Z",
            "from":{"name":"sender","mail_address":"test@example.com"},"body_html":"PHA-SGk8L3A-"
        }}],"total":1,"notice":"partial","has_more":false,"page_token":"ignored"})),
        success(json!({})),
    ]).await;
    let client = client(addr);
    let resource = client.mail().user_mailbox;
    let option = user();
    let query = SearchUserMailboxQuery::new("a/b")
        .from(&["sender"])
        .to(&["to"])
        .cc(&["cc"])
        .bcc(&["bcc"])
        .subject("report")
        .folders(&["inbox", "a/b"])
        .labels(&["Team/X"])
        .has_attachment(false)
        .is_unread(false)
        .received_between("2026-01-01T00:00:00+08:00", "2026-01-02T00:00:00Z")
        .page(PageQuery::new().page_size(15).page_token("start"));
    let mut pages = resource.search_pages(query, &option);
    assert_eq!(pages.next_page_token(), Some("start"));
    assert!(requests.lock().unwrap().is_empty());
    let first = pages.next().await.unwrap().unwrap().data.unwrap();
    assert!(first.items.as_ref().unwrap().is_empty());
    assert_eq!(first.notice.as_deref(), Some("truncated"));
    assert_eq!(first.next_page_token(), Some("x+/="));
    assert!(matches!(pages.next().await, Err(LarkError::Api(err)) if err.code == 6007));
    assert_eq!(pages.next_page_token(), Some("x+/="));
    let last = pages.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(last.total, Some(1));
    assert_eq!(last.notice.as_deref(), Some("partial"));
    assert_eq!(last.next_page_token(), None);
    let hit = &last.items.unwrap()[0];
    assert_eq!(hit.id.as_deref(), Some("hit"));
    assert_eq!(hit.display_info.as_deref(), Some("<h>report</h>"));
    let meta = hit.meta_data.as_ref().unwrap();
    assert_eq!(meta.message_biz_id.as_deref(), Some("msg"));
    assert_eq!(meta.from.as_ref().unwrap().name.as_deref(), Some("sender"));
    assert_eq!(meta.body_html.as_deref(), Some("PHA-SGk8L3A-"));
    assert!(pages.next().await.unwrap().is_none());
    let keyword = "邮".repeat(50);
    resource
        .search(&SearchUserMailboxQuery::new("me").query(&keyword), &option)
        .await
        .unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for (request, token) in requests.iter().zip(["start", "x%2B%2F%3D", "x%2B%2F%3D"]) {
        check(
            request,
            &format!(
                "POST /open-apis/mail/v1/user_mailboxes/a%2Fb/search?page_size=15&page_token={token}"
            ),
            "user",
            Some(
                json!({"filter":{"from":["sender"],"to":["to"],"cc":["cc"],"bcc":["bcc"],
                "subject":"report","folder":["inbox","a/b"],"label":["Team/X"],
                "is_unread":false,"has_attachment":false,
                "create_time":{"start_time":"2026-01-01T00:00:00+08:00","end_time":"2026-01-02T00:00:00Z"}}}),
            ),
        );
    }
    check(
        &requests[3],
        "POST /open-apis/mail/v1/user_mailboxes/me/search",
        "user",
        Some(json!({"query":keyword})),
    );
    server.abort();
}

#[tokio::test]
async fn mail_search_stops_on_missing_or_repeated_continuations() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"has_more":true,"page_token":""})),
        success(json!({"has_more":true,"page_token":"B"})),
        success(json!({"has_more":true,"page_token":"A"})),
    ])
    .await;
    let client = client(addr);
    let option = user();
    let resource = client.mail().user_mailbox;
    let query = SearchUserMailboxQuery::new("me")
        .query("abc")
        .page(PageQuery::new().page_token("A"));
    let mut missing = resource.search_pages(query, &option);
    assert!(matches!(
        missing.next().await,
        Err(LarkError::MissingPageToken)
    ));
    assert!(missing.next().await.unwrap().is_none());
    let mut repeated = resource.search_pages(query, &option);
    assert!(repeated.next().await.unwrap().is_some());
    assert!(matches!(
        repeated.next().await,
        Err(LarkError::RepeatedPageToken)
    ));
    assert!(repeated.next().await.unwrap().is_none());
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

async fn reject_mail_reads(client: &LarkClient, mailbox: &str, option: &RequestOption) {
    let mail = client.mail();
    let messages = mail.user_mailbox_message;
    for err in [
        messages
            .list_by_query(&ListUserMailboxMessageQuery::new(mailbox), option)
            .await
            .unwrap_err(),
        messages.get(mailbox, "id", option).await.unwrap_err(),
        mail.user_mailbox_message_attachment
            .download_url(mailbox, "id", &["a"], option)
            .await
            .unwrap_err(),
        mail.user_mailbox_template_attachment
            .download_url(mailbox, "id", &["a"], option)
            .await
            .unwrap_err(),
        messages
            .batch_get(
                mailbox,
                &BatchGetUserMailboxMessageReqBody::new(&["id"]),
                option,
            )
            .await
            .unwrap_err(),
        mail.user_mailbox
            .search(
                &SearchUserMailboxQuery::new(mailbox).is_unread(false),
                option,
            )
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
}

#[tokio::test]
async fn mail_reads_validate_identity_filters_and_bounds_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    reject_mail_reads(&client, "..", &user()).await;
    for option in [
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            headers: Some(headers.clone()),
            ..user()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
    ] {
        reject_mail_reads(&client, "a@example.com", &option).await;
    }
    reject_mail_reads(&client, "me", &tenant()).await;
    reject_mail_reads(&client, "me", &RequestOption::default()).await;
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    reject_mail_reads(&overridden, "me", &user()).await;
    let mail = client.mail();
    let messages = mail.user_mailbox_message;
    let list = ListUserMailboxMessageQuery::new("me");
    for query in [
        list.page(PageQuery::new().page_size(0)),
        list.page(PageQuery::new().page_size(21)),
        list.page(PageQuery::new().page_token("")),
        list.folder_id("INBOX").label_id("FLAGGED"),
        list.label_id(" "),
        list.folder_id(""),
    ] {
        assert!(matches!(
            messages.list_by_query(&query, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for ids in [&[][..], &["a", " "]] {
        assert!(matches!(
            messages
                .batch_get("me", &BatchGetUserMailboxMessageReqBody::new(ids), &user())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(matches!(
        messages.get("me", ".", &user()).await,
        Err(LarkError::IllegalParam(_))
    ));
    for (id, ids) in [
        (".", &["a"][..]),
        ("..", &["a"]),
        (" ", &["a"]),
        ("id", &[]),
        ("id", &["a", " "]),
    ] {
        let option = RequestOption::default();
        for error in [
            mail.user_mailbox_message_attachment
                .download_url("a@example.com", id, ids, &option)
                .await
                .unwrap_err(),
            mail.user_mailbox_template_attachment
                .download_url("a@example.com", id, ids, &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(error, LarkError::IllegalParam(_)));
        }
    }
    let search = SearchUserMailboxQuery::new("me");
    let keyword = "邮".repeat(51);
    for query in [
        search,
        search.query(&keyword),
        search.from(&[]),
        search.labels(&[" "]),
        search.subject(" "),
        search.is_unread(true).page(PageQuery::new().page_size(16)),
        search.is_unread(true).page(PageQuery::new().page_size(0)),
        search.is_unread(true).page(PageQuery::new().page_token("")),
        search.received_between("bad", "2026-01-01T00:00:00Z"),
        search.received_between("2026-01-02T00:00:00Z", "2026-01-01T00:00:00Z"),
    ] {
        assert!(matches!(
            mail.user_mailbox.search(&query, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(matches!(
        mail.user_mailbox
            .search(
                &SearchUserMailboxQuery::new("a@example.com").query("x"),
                &tenant()
            )
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn mail_reads_redact_typed_raw_and_bridge_diagnostics() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let rejected = http_response_with_headers(
        403,
        "X-Request-Id: safe-id\r\nContent-Type: application/json\r\n",
        r#"{"code":9499,"msg":"private-echo","data":"private-bad"}"#,
    );
    let mut replies = vec![rejected; 20];
    let linked = success(
        json!({"download_urls":[{"attachment_id":"private-id","download_url":"https://files.invalid/?sig=private-signature"}]}),
    );
    replies.extend([linked.clone(), linked]);
    replies.push(success(json!({"message":{"subject":"private-content"}})));
    replies.push(http_response(
        200,
        r#"{"code":7654,"msg":"public-control"}"#,
    ));
    let (addr, server, requests) = mock_server_with_requests(replies).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let mail = client.mail();
    let messages = mail.user_mailbox_message;
    let option = user();
    let mailbox = "private-mail@example.com";
    let query = SearchUserMailboxQuery::new(mailbox).query("private-query");
    let batch = BatchGetUserMailboxMessageReqBody::new(&["private-message"])
        .format(MailMessageFormat::Full);
    assert_eq!(
        json!(batch),
        json!({"message_ids":["private-message"],"format":"full"})
    );
    let template_endpoint = GoCompatibilityEndpoint::GetMailV1UserMailboxesByUserMailboxIdTemplatesByTemplateIdAttachmentsDownloadUrl;
    let status_endpoint =
        GoCompatibilityEndpoint::GetMailV1UserMailboxesByUserMailboxIdMessagesByMessageIdSendStatus;
    let mut errors = vec![
        messages
            .send(mailbox, &outgoing_mail(), &option)
            .await
            .unwrap_err(),
        messages
            .send_status(mailbox, "private-id", &option)
            .await
            .unwrap_err(),
        client
            .go_compatibility()
            .request(
                status_endpoint,
                [("user_mailbox_id", mailbox), ("message_id", "private-id")],
                [] as [(&str, &str); 0],
                None,
                &option,
            )
            .await
            .unwrap_err(),
        messages
            .list(mailbox, None, Some("private-cursor"), None, None, &option)
            .await
            .unwrap_err(),
        messages
            .get(mailbox, "private-id", &option)
            .await
            .unwrap_err(),
        messages
            .batch_get(mailbox, &batch, &option)
            .await
            .unwrap_err(),
        mail.user_mailbox.search(&query, &option).await.unwrap_err(),
        mail.user_mailbox_message_attachment
            .download_url(mailbox, "private-id", &["private-attachment"], &option)
            .await
            .unwrap_err(),
        mail.user_mailbox_template_attachment
            .download_url(mailbox, "private-id", &["private-attachment"], &option)
            .await
            .unwrap_err(),
        client
            .go_compatibility()
            .request(
                template_endpoint,
                [
                    ("user_mailbox_id", mailbox),
                    ("template_id", "private-template"),
                ],
                [("attachment_ids", "private-attachment")],
                None,
                &option,
            )
            .await
            .unwrap_err(),
    ];
    for (endpoint, body) in [
        (
            GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdMessagesBatchGet,
            json!(batch),
        ),
        (
            GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdSearch,
            json!(query),
        ),
    ] {
        errors.push(
            client
                .go_compatibility()
                .request(
                    endpoint,
                    [("user_mailbox_id", mailbox)],
                    [("page_token", "private-cursor")],
                    Some(ReqBody::Json(body.into())),
                    &option,
                )
                .await
                .unwrap_err(),
        );
    }
    for (method, path) in [
        (http::Method::GET, "messages"),
        (http::Method::GET, "messages/private-id"),
        (
            http::Method::GET,
            "messages/private-id/attachments/download_url",
        ),
        (
            http::Method::GET,
            "templates/private-id/attachments/download_url",
        ),
        (http::Method::POST, "messages/send"),
        (http::Method::GET, "messages/private-id/send_status"),
        (http::Method::POST, "messages/batch_get"),
        (http::Method::POST, "search"),
    ] {
        let parent = if method == http::Method::GET && !path.starts_with("templates/") {
            ".."
        } else {
            "%2e%2e"
        };
        let mut req = ApiReq::new(
            method,
            format!("/gateway/open-apis/mail/v1/user_mailboxes/{mailbox}/extra/{parent}/{path}/"),
        );
        req.query_params.set("page_token", "private-cursor");
        if req.http_method == http::Method::POST {
            req.body = Some(ReqBody::Json(json!({"query":"private-query"}).into()));
        }
        errors.push(
            client
                .raw_request_typed_with_token::<serde_json::Value>(
                    req,
                    AccessTokenType::User,
                    &option,
                )
                .await
                .unwrap_err(),
        );
    }
    for err in errors {
        assert!(err.mail_body_decode_failure().is_none());
        assert!(!format!("{err:?} {err}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected platform rejection")
        };
        assert_eq!(e.code, 9499);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let message_links = mail
        .user_mailbox_message_attachment
        .download_url("me", "private-message", &["private-id"], &option)
        .await
        .unwrap();
    let template_links = mail
        .user_mailbox_template_attachment
        .download_url(mailbox, "private-template", &["private-id"], &tenant())
        .await
        .unwrap();
    assert!(!format!("{message_links:?} {template_links:?}").contains("private-"));
    for links in [
        message_links.data.unwrap().download_urls,
        template_links.data.unwrap().download_urls,
    ] {
        assert!(!format!("{links:?}").contains("private-"));
        assert_eq!(
            links[0].download_url.as_deref(),
            Some("https://files.invalid/?sig=private-signature")
        );
    }
    let response = messages.get(mailbox, "private-id", &option).await.unwrap();
    assert!(!format!("{response:?}").contains("private-"));
    assert_eq!(
        response.data.unwrap().message.unwrap().subject.as_deref(),
        Some("private-content")
    );
    for (method, path) in [
        (http::Method::GET, "search"),
        (http::Method::POST, "messages/id/send_status"),
        (http::Method::GET, "messages/id/more/send_status"),
        (http::Method::POST, "messages/send_preview"),
        (http::Method::POST, "messages/id/attachments/download_url"),
        (
            http::Method::GET,
            "templates/id/other/attachments/download_url",
        ),
        (http::Method::GET, "messages/id/attachments/download_urls"),
    ] {
        let control = ApiReq::new(
            method,
            format!("/open-apis/mail/v1/user_mailboxes/me/{path}"),
        );
        let err = client
            .raw_request_typed_with_token::<serde_json::Value>(
                control,
                AccessTokenType::User,
                &option,
            )
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::Api(e) if e.msg == "public-control"));
    }
    assert_eq!(requests.lock().unwrap().len(), 30);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), 30);
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn mail_attachment_links_encode_ids_once_and_preserve_partial_results() {
    let link = "https://files.example.invalid/a%2Fb?sig=private-value%2By";
    let data = json!({
        "download_urls":[{"attachment_id":"a+/=","download_url":link}],
        "failed_ids":["b"],
        "failed_reasons":[{"attachment_id":"b","reason":"attachment_not_found"}]
    });
    let mut template_data = data.clone();
    template_data.as_object_mut().unwrap().remove("failed_ids");
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(data.clone()), success(template_data.clone())])
            .await;
    let client = client(addr);
    let response = client
        .mail()
        .user_mailbox_message_attachment
        .download_url(
            "a/中%2F@example.com",
            "id/part%2F",
            &["a+/=", "b"],
            &tenant(),
        )
        .await
        .unwrap();
    let template = client
        .mail()
        .user_mailbox_template_attachment
        .download_url("me", "中/part%2F", &["a+/=", "b"], &user())
        .await
        .unwrap();
    assert_eq!(json!(template.data.unwrap()), template_data);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "GET /open-apis/mail/v1/user_mailboxes/a%2F%E4%B8%AD%252F@example.com/messages/id%2Fpart%252F/attachments/download_url?attachment_ids=a%2B%2F%3D&attachment_ids=b",
        "tenant",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/mail/v1/user_mailboxes/me/templates/%E4%B8%AD%2Fpart%252F/attachments/download_url?attachment_ids=a%2B%2F%3D&attachment_ids=b",
        "user",
        None,
    );
    assert!(!format!("{response:?}").contains("private-"));
    let result = response.data.unwrap();
    assert_eq!(json!(result), data);
    assert!(!format!("{:?}", result.download_urls).contains("private-"));
    server.abort();
}

#[tokio::test]
async fn signed_downloads_require_https_and_hide_transport_errors() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mail = client.mail();
    for url in [
        format!("http://{addr}/?sig=private-value"),
        format!("https://private-user:pass@{addr}/"),
        format!("https://@{addr}/"),
        "https:///private-missing-host".into(),
        "https://?sig=private-value".into(),
        "/private-relative".into(),
    ] {
        for err in [
            mail.user_mailbox_message_attachment
                .download(&url, 3)
                .await
                .unwrap_err(),
            mail.user_mailbox_template_attachment
                .download(&url, 3)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
            assert!(!format!("{err:?} {err}").contains("private-"));
            assert!(err.mail_attachment_download_failure().is_none());
        }
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "https://{}/?sig=private-value",
        listener.local_addr().unwrap()
    );
    let server = tokio::spawn(async move {
        drop(listener.accept().await.unwrap());
    });
    let err = mail
        .user_mailbox_message_attachment
        .download(&url, 3)
        .await
        .unwrap_err();
    assert_eq!(
        err.mail_attachment_download_failure(),
        Some(&MailAttachmentDownloadFailure::Request)
    );
    assert!(!format!("{err:?} {err}").contains("private-"));
    server.await.unwrap();
}

#[tokio::test]
async fn mail_send_never_replays_after_timeout_redirect_or_token_rejection() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response(504, ""),
        http_response_with_headers(307, "Location: /redirect\r\n", ""),
        http_response(
            200,
            r#"{"code":99991663,"msg":"private-echo","data":false}"#,
        ),
    ])
    .await;
    let client = client(addr);
    let messages = client.mail().user_mailbox_message;
    let mut body = SendUserMailboxMessageReqBody {
        subject: Some("private-subject".into()),
        ..Default::default()
    };
    let option = user();
    for key in [None, Some("private-key")] {
        body.dedupe_key = key.map(str::to_owned);
        assert!(matches!(
            messages.send("me", &body, &option).await,
            Err(LarkError::ServerTimeout(_))
        ));
    }
    assert!(
        matches!(messages.send("me", &body, &option).await, Err(LarkError::Http(aioduct::Error::Status(code))) if code == 307)
    );
    let err = messages.send("me", &body, &option).await.unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    assert!(matches!(err,LarkError::Api(e) if e.code == 99991663));
    assert_eq!(requests.lock().unwrap().len(), 4);
    server.abort();
}

fn outgoing_mail() -> SendUserMailboxMessageReqBody {
    SendUserMailboxMessageReqBody {
        subject: Some("private-subject".into()),
        to: Some(
            serde_json::from_value(json!([{"mail_address":"private-recipient@example.invalid"}]))
                .unwrap(),
        ),
        body_plain_text: Some("private-content".into()),
        dedupe_key: Some("private-key".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn mail_delivery_is_explicit_and_keeps_each_recipient_status() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"message_id":"private-id/中%2F","thread_id":"private-thread"})),
        http_response(504, ""),
        success(json!({"message_id":"private-id/中%2F","details":[
            {"recipient":{"mail_address":"private-recipient@example.invalid","name":"private-name"},"status":4,"last_updated_time":4102444800_i64},
            {"recipient":{"mail_address":"private-other@example.invalid"},"status":3},
            {"status":77}, {"status":0}, {}
        ]})),
        success(json!({})),
    ]).await;
    let client = client(addr);
    let messages = client.mail().user_mailbox_message;
    let mailbox = "a/中%2F@example.invalid";
    let body = outgoing_mail();
    let option = user();
    let sent = messages.send(mailbox, &body, &option).await.unwrap();
    assert_eq!(requests.lock().unwrap().len(), 1);
    assert!(!format!("{body:?} {sent:?} {:?}", sent.data).contains("private-"));
    let sent = sent.data.unwrap();
    assert_eq!(sent.thread_id.as_deref(), Some("private-thread"));
    let id = sent.message_id.unwrap();
    let response = messages.send_status(mailbox, &id, &option).await.unwrap();
    assert!(!format!("{response:?} {:?}", response.data).contains("private-"));
    let data = response.data.unwrap();
    assert_eq!(data.message_id.as_ref(), Some(&id));
    let details = data.details.unwrap();
    assert!(!format!("{details:?}").contains("private-"));
    assert_eq!(
        details.iter().map(|d| d.status).collect::<Vec<_>>(),
        [Some(4), Some(3), Some(77), Some(0), None]
    );
    let recipient = details[0].recipient.as_ref().unwrap();
    assert_eq!(
        recipient.mail_address.as_deref(),
        Some("private-recipient@example.invalid")
    );
    assert_eq!(recipient.name.as_deref(), Some("private-name"));
    assert_eq!(details[0].last_updated_time, Some(4102444800));
    assert!(details[1].last_updated_time.is_none());
    assert!(details[2].recipient.is_none());
    let missing = messages
        .send_status("me", "message", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(missing.details.is_none() && missing.message_id.is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "POST /open-apis/mail/v1/user_mailboxes/a%2F%E4%B8%AD%252F@example.invalid/messages/send",
        "user",
        Some(
            json!({"subject":"private-subject","to":[{"mail_address":"private-recipient@example.invalid"}],"body_plain_text":"private-content","dedupe_key":"private-key"}),
        ),
    );
    for req in &requests[1..3] {
        check(
            req,
            "GET /open-apis/mail/v1/user_mailboxes/a%2F%E4%B8%AD%252F@example.invalid/messages/private-id%2F%E4%B8%AD%252F/send_status",
            "user",
            None,
        );
    }
    check(
        &requests[3],
        "GET /open-apis/mail/v1/user_mailboxes/me/messages/message/send_status",
        "user",
        None,
    );
    server.abort();
}
