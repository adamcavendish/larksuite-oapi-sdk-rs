mod common;

use std::sync::Mutex;

use larksuite_oapi_sdk_rs::events::mail::P2UserMailboxEventMessageReceivedV1;
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::go_compatibility::GoCompatibilityEndpoint;
use larksuite_oapi_sdk_rs::service::mail::{
    BatchGetUserMailboxMessageReqBody, BatchModifyUserMailboxThreadReqBody,
    BatchTrashUserMailboxThreadReqBody, Folder, GetUserMailboxMessageQuery,
    ListUserMailboxMessageQuery, MailAttachmentDownloadFailure, MailAutoReplyUpdate,
    MailBodyDecodeFailure, MailDraftFormat, MailDraftSendOutcome, MailDraftSendTime,
    MailMessageChanges, MailMessageFormat, MailRecallOutcome, Message, SearchUserMailboxQuery,
    SendUserMailboxMessageReqBody, UserSenderItem,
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
        .max_attempts(3)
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
    let drafts = client.mail().user_mailbox_draft;
    let messages = client.mail().user_mailbox_message;
    for error in [
        drafts
            .list(mailbox, PageQuery::new(), option)
            .await
            .unwrap_err(),
        drafts.create(mailbox, b"EML", option).await.unwrap_err(),
        drafts
            .send(mailbox, "id", MailDraftSendTime::Now, option)
            .await
            .unwrap_err(),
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
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    assert!(matches!(
        events.unsubscribe("me", &option).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. }
        ))
    ));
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
    assert_eq!(subscribers[0].open_id().map(|id| id.as_str()), Some("ou_1"));
    assert_eq!(
        subscribers[1].user_id().map(|id| id.as_str()),
        Some("user_2")
    );
    assert_eq!(
        subscribers[2].union_id().map(|id| id.as_str()),
        Some("on_3")
    );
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

async fn reject_mail_operations(client: &LarkClient, mailbox: &str, option: &RequestOption) {
    for err in management_errors(client, mailbox, option).await {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    let mail = client.mail();
    let messages = mail.user_mailbox_message;
    let folders = mail.user_mailbox_folder;
    for err in personal_mail_errors(client, mailbox, option).await {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    let folder = Folder::default();
    for err in [
        folders.get(mailbox, "id", option).await.unwrap_err(),
        mail.user_mailbox_label
            .get(mailbox, "id", option)
            .await
            .unwrap_err(),
        mail.user_mailbox_label
            .list(mailbox, option)
            .await
            .unwrap_err(),
        folders.create(mailbox, &folder, option).await.unwrap_err(),
        folders.list(mailbox, None, option).await.unwrap_err(),
        folders
            .patch(mailbox, "id", &folder, option)
            .await
            .unwrap_err(),
        folders.delete(mailbox, "id", option).await.unwrap_err(),
        messages
            .list_by_query(&ListUserMailboxMessageQuery::new(mailbox), option)
            .await
            .unwrap_err(),
        messages.get(mailbox, "id", option).await.unwrap_err(),
        mail.user_mailbox_sent_message
            .recall(mailbox, "id", option)
            .await
            .unwrap_err(),
        mail.user_mailbox_sent_message
            .get_recall_detail(mailbox, "id", option)
            .await
            .unwrap_err(),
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
async fn mail_operations_validate_identity_filters_and_bounds_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    for id in ["", " ", ".", ".."] {
        reject_mail_operations(&client, id, &user()).await;
    }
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
        reject_mail_operations(&client, "a@example.com", &option).await;
    }
    reject_mail_operations(&client, "me", &tenant()).await;
    reject_mail_operations(&client, "me", &RequestOption::default()).await;
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    reject_mail_operations(&overridden, "me", &user()).await;
    let mail = client.mail();
    let messages = mail.user_mailbox_message;
    let sent = mail.user_mailbox_sent_message;
    let managed = RequestOption::default();
    let folders = mail.user_mailbox_folder;
    for id in ["", " ", ".", ".."] {
        for error in [
            folders
                .get("a@example.com", id, &managed)
                .await
                .unwrap_err(),
            mail.user_mailbox_label
                .get("a@example.com", id, &managed)
                .await
                .unwrap_err(),
            folders
                .patch("a@example.com", id, &Folder::default(), &managed)
                .await
                .unwrap_err(),
            folders
                .delete("a@example.com", id, &managed)
                .await
                .unwrap_err(),
            sent.recall("me", id, &user()).await.unwrap_err(),
            sent.get_recall_detail("me", id, &user()).await.unwrap_err(),
        ] {
            assert!(matches!(error, LarkError::IllegalParam(_)));
        }
    }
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
async fn mail_requests_redact_typed_raw_and_bridge_diagnostics() {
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
    let mut replies = vec![rejected; 38 + MANAGEMENT_CALLS + MAILBOX_PREFERENCE_CALLS];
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
        mail.user_mailbox_sent_message
            .recall(mailbox, "private-id", &option)
            .await
            .unwrap_err(),
        mail.user_mailbox_sent_message
            .get_recall_detail(mailbox, "private-id", &option)
            .await
            .unwrap_err(),
        mail.user_mailbox_draft
            .send(mailbox, "private-draft", MailDraftSendTime::Now, &option)
            .await
            .unwrap_err(),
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
    errors.extend(all_management_errors(&client, mailbox, &option).await);
    errors.extend(personal_mail_errors(&client, mailbox, &option).await);
    for (endpoint, id) in [
        (
            GoCompatibilityEndpoint::GetMailV1UserMailboxesByUserMailboxIdFoldersByFolderId,
            Some("folder_id"),
        ),
        (
            GoCompatibilityEndpoint::GetMailV1UserMailboxesByUserMailboxIdLabelsByLabelId,
            Some("label_id"),
        ),
        (
            GoCompatibilityEndpoint::GetMailV1UserMailboxesByUserMailboxIdLabels,
            None,
        ),
    ] {
        let mut params = vec![("user_mailbox_id", mailbox)];
        if let Some(key) = id {
            params.push((key, "private-id/part"));
        }
        errors.push(
            client
                .go_compatibility()
                .request(endpoint, params, [] as [(&str, &str); 0], None, &option)
                .await
                .unwrap_err(),
        );
    }
    let folders = mail.user_mailbox_folder;
    let mut folder = Folder::default();
    folder.name = Some("private-name".into());
    errors.extend([
        folders
            .get(mailbox, "private-folder", &option)
            .await
            .unwrap_err(),
        mail.user_mailbox_label
            .get(mailbox, "private-label", &option)
            .await
            .unwrap_err(),
        mail.user_mailbox_label
            .list(mailbox, &option)
            .await
            .unwrap_err(),
        folders.list(mailbox, Some(2), &option).await.unwrap_err(),
        folders
            .patch(mailbox, "private-id/a", &folder, &option)
            .await
            .unwrap_err(),
        folders
            .delete(mailbox, "private-id/a", &option)
            .await
            .unwrap_err(),
    ]);
    for endpoint in [
        GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdMessagesByMessageIdRecall,
        GoCompatibilityEndpoint::GetMailV1UserMailboxesByUserMailboxIdMessagesByMessageIdRecall,
    ] {
        errors.push(
            client
                .go_compatibility()
                .request(
                    endpoint,
                    [("user_mailbox_id", mailbox), ("message_id", "private-id")],
                    [] as [(&str, &str); 0],
                    None,
                    &option,
                )
                .await
                .unwrap_err(),
        );
    }
    for (endpoint, body) in [
        (
            GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdDrafts,
            json!({"raw":"private-eml"}),
        ),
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
        (http::Method::GET, "folders/private-folder"),
        (http::Method::GET, "labels/private-label"),
        (http::Method::GET, "labels"),
        (http::Method::GET, "allow_senders"),
        (http::Method::GET, "blocked_senders"),
        (http::Method::GET, "settings/auto_reply"),
        (http::Method::GET, "settings/auto_reply/images/download_url"),
        (http::Method::PUT, "settings/auto_reply"),
        (http::Method::POST, "allow_senders/batch_create"),
        (http::Method::POST, "allow_senders/batch_remove"),
        (http::Method::POST, "blocked_senders/batch_create"),
        (http::Method::POST, "blocked_senders/batch_remove"),
        (
            http::Method::GET,
            "messages/private-id/attachments/download_url",
        ),
        (
            http::Method::GET,
            "templates/private-id/attachments/download_url",
        ),
        (http::Method::GET, "drafts"),
        (http::Method::GET, "drafts/private-id"),
        (http::Method::POST, "drafts"),
        (http::Method::PUT, "drafts/private-id"),
        (http::Method::DELETE, "drafts/private-id"),
        (http::Method::POST, "drafts/private-id/send"),
        (
            http::Method::POST,
            "messages/private-id/cancel_scheduled_send",
        ),
        (http::Method::POST, "messages/send"),
        (http::Method::GET, "messages/private-id/send_status"),
        (http::Method::GET, "messages/private-id/recall"),
        (http::Method::POST, "messages/private-id/recall"),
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
        if matches!(req.http_method, http::Method::POST | http::Method::PUT) {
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
        (http::Method::GET, "messages/id/more/recall"),
        (http::Method::PUT, "messages/id/recall"),
        (http::Method::GET, "messages/id/more/send_status"),
        (http::Method::POST, "messages/send_preview"),
        (http::Method::POST, "drafts//send"),
        (http::Method::GET, "drafts/id/send"),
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
    assert_eq!(
        requests.lock().unwrap().len(),
        52 + MANAGEMENT_CALLS + MAILBOX_PREFERENCE_CALLS
    );
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(
        logs.matches("lark.request method=").count(),
        52 + MANAGEMENT_CALLS + MAILBOX_PREFERENCE_CALLS
    );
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
            Err(LarkError::Transport(
                larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
            ))
        ));
    }
    assert!(matches!(
        messages.send("me", &body, &option).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. }
        ))
    ));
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

#[tokio::test]
async fn mail_posts_do_not_replay_through_raw_or_compatibility_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(504, "")]).await;
    let client = client(addr);
    let option = user();
    let bridge = client.go_compatibility();
    for (endpoint, id) in [
        (GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdDrafts, None),
        (
            GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdDraftsByDraftIdSend,
            Some("draft_id"),
        ),
        (
            GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdMessagesByMessageIdCancelScheduledSend,
            Some("message_id"),
        ),
        (
            GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdMessagesByMessageIdRecall,
            Some("message_id"),
        ),
    ] {
        let mut params = vec![("user_mailbox_id", "me")];
        if let Some(key) = id {
            params.push((key, "a/b"));
        }
        let err = bridge
            .request(endpoint, params, [] as [(&str, &str); 0], None, &option)
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {status: 504, ..})));
    }
    assert_eq!(requests.lock().unwrap().len(), 4);
    for action in [
        "folders",
        "labels",
        "messages/send",
        "drafts",
        "drafts/a%2Fb/send",
        "drafts/open-apis/send",
        "messages/m/cancel_scheduled_send",
        "messages/m%2Fid/recall",
    ] {
        let req = ApiReq::new(
            http::Method::POST,
            format!("/gateway/open-apis/mail/v1/user_mailboxes/me/{action}"),
        );
        let err = client
            .raw_request_with_token(req, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
        ));
    }
    assert_eq!(requests.lock().unwrap().len(), 12);
    for action in [
        "drafts/other/send_preview",
        "drafts/extra/id/send",
        "messages/id/send",
        "drafts/id/cancel_scheduled_send",
        "messages/extra/id/recall",
    ] {
        let req = ApiReq::new(
            http::Method::POST,
            format!("/open-apis/mail/v1/user_mailboxes/me/{action}"),
        );
        let err = client
            .raw_request_with_token(req, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
        ));
    }
    assert_eq!(requests.lock().unwrap().len(), 27);
    server.abort();
}

#[tokio::test]
async fn draft_changes_encode_whole_messages_and_use_the_latest_id() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"draft":{"id":"private-a/%2F"},"reference":"private-preview"})),
        success(json!({"draft":{"id":"private-b","message":{"subject":"private-subject"}},"reference":"private-new"})),
        success(json!({"draft":{"id":"private-b","message":{"raw":"private-raw"}}})),
        success(json!({})),
        success(json!({})),
        success(json!({})),
        http_response(200, r#"{"code":0}"#),
    ]).await;
    let client = client(addr);
    let drafts = client.mail().user_mailbox_draft;
    let option = user();
    let mailbox = "a/中%2F@example.invalid";
    let saved = drafts
        .create(mailbox, b"Subject: one\r\n\r\nX\xfb\xff", &option)
        .await
        .unwrap();
    assert!(!format!("{saved:?} {:?}", saved.data).contains("private-"));
    let data = saved.data.unwrap();
    assert_eq!(data.reference.as_deref(), Some("private-preview"));
    let id = data.draft.unwrap().id.unwrap();
    let updated = drafts
        .update(mailbox, &id, b"Subject: two\r\n\r\nreplacement", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(updated.reference.as_deref(), Some("private-new"));
    let draft = updated.draft.unwrap();
    assert!(!format!("{draft:?}").contains("private-"));
    assert_eq!(
        draft.message.unwrap().subject.as_deref(),
        Some("private-subject")
    );
    let id = draft.id.unwrap();
    assert_eq!(id, "private-b");
    let read = drafts
        .get(mailbox, &id, Some(MailDraftFormat::Raw), &option)
        .await
        .unwrap();
    let message = read.data.unwrap().draft.unwrap().message.unwrap();
    assert_eq!(message.raw.as_deref(), Some("private-raw"));
    for format in [
        Some(MailDraftFormat::Full),
        Some(MailDraftFormat::Metadata),
        None,
    ] {
        assert!(
            drafts
                .get(mailbox, &id, format, &option)
                .await
                .unwrap()
                .success()
        );
    }
    let deleted = drafts.delete(mailbox, &id, &option).await.unwrap();
    assert!(deleted.success() && deleted.data.is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 7);
    let path = "/open-apis/mail/v1/user_mailboxes/a%2F%E4%B8%AD%252F@example.invalid/drafts";
    check(
        &requests[0],
        &format!("POST {path}"),
        "user",
        Some(json!({"raw":"U3ViamVjdDogb25lDQoNClj7_w=="})),
    );
    check(
        &requests[1],
        &format!("PUT {path}/private-a%2F%252F"),
        "user",
        Some(json!({"raw":"U3ViamVjdDogdHdvDQoNCnJlcGxhY2VtZW50"})),
    );
    for (req, query) in
        requests[2..6]
            .iter()
            .zip(["?format=raw", "?format=full", "?format=metadata", ""])
    {
        check(req, &format!("GET {path}/private-b{query}"), "user", None);
    }
    check(
        &requests[6],
        &format!("DELETE {path}/private-b"),
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn draft_send_checks_mailbox_policy_before_message_id_and_never_polls() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"message_id":"private-id","automation_send_disable":{"reason":"private-reason","reference":"private-link"}})),
        success(json!({"automation_send_disable":{}})),
        success(json!({"message_id":"  "})),
        http_response(200, r#"{"code":0}"#),
        success(json!({"message_id":"m/1%2F","thread_id":"thread","recall_status":"new-value"})),
        success(json!({})),
    ]).await;
    let client = client(addr);
    let drafts = client.mail().user_mailbox_draft;
    let option = user();
    for reason in [Some("private-reason"), None] {
        let sent = drafts
            .send("me", "d/1%2F", MailDraftSendTime::Now, &option)
            .await
            .unwrap();
        assert!(!sent.success());
        let MailDraftSendOutcome::Disabled(block) = sent.outcome() else {
            panic!("expected a policy block")
        };
        assert!(!format!("{sent:?} {:?} {block:?}", sent.data).contains("private-"));
        assert_eq!(block.reason.as_deref(), reason);
        if reason.is_some() {
            assert_eq!(block.reference.as_deref(), Some("private-link"));
            assert_eq!(sent.data.unwrap().message_id.as_deref(), Some("private-id"));
        }
    }
    for _ in 0..2 {
        let sent = drafts
            .send("me", "d/1%2F", MailDraftSendTime::Now, &option)
            .await
            .unwrap();
        assert!(!sent.success());
        assert!(matches!(sent.outcome(), MailDraftSendOutcome::Unknown));
    }
    let at = time::OffsetDateTime::now_utc().unix_timestamp() + 3600;
    let sent = drafts
        .send("me", "d/1%2F", MailDraftSendTime::At(at), &option)
        .await
        .unwrap();
    assert!(sent.success());
    let data = sent.data.as_ref().unwrap();
    assert_eq!(data.thread_id.as_deref(), Some("thread"));
    assert_eq!(data.recall_status.as_deref(), Some("new-value"));
    let MailDraftSendOutcome::Accepted(id) = sent.outcome() else {
        panic!("expected an accepted submission")
    };
    let cancelled = drafts
        .cancel_scheduled_send("me", id, &option)
        .await
        .unwrap();
    assert!(cancelled.success() && cancelled.data.is_some());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    let path = "POST /open-apis/mail/v1/user_mailboxes/me/drafts/d%2F1%252F/send";
    for req in &requests[..4] {
        check(req, path, "user", None);
    }
    check(
        &requests[4],
        path,
        "user",
        Some(json!({"send_time":at.to_string()})),
    );
    check(
        &requests[5],
        "POST /open-apis/mail/v1/user_mailboxes/me/messages/m%2F1%252F/cancel_scheduled_send",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn draft_pages_resume_across_empty_pages_and_stop_on_invalid_cursors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!({"has_more":true,"page_token":"next+/= %"})),
        http_response(200, r#"{"code":123,"msg":"private-echo"}"#),
        success(json!({"items":[{"id":"private-id"}],"has_more":false})),
        success(json!({"has_more":true,"page_token":"start"})),
        success(json!({"has_more":true})),
    ])
    .await;
    let client = client(addr);
    let drafts = client.mail().user_mailbox_draft;
    let option = user();
    let page = PageQuery::new().page_size(100).page_token("start");
    let mut pages = drafts.list_pages("me", page, &option);
    assert!(requests.lock().unwrap().is_empty());
    assert!(
        pages
            .next()
            .await
            .unwrap()
            .unwrap()
            .data
            .unwrap()
            .items
            .is_empty()
    );
    assert!(matches!(pages.next().await, Err(LarkError::Api(_))));
    assert_eq!(pages.next_page_token(), Some("next+/= %"));
    let last = pages.next().await.unwrap().unwrap();
    assert!(!format!("{last:?} {:?}", last.data).contains("private-"));
    assert_eq!(
        last.data.unwrap().items[0].id.as_deref(),
        Some("private-id")
    );
    assert!(pages.next().await.unwrap().is_none());
    for missing in [false, true] {
        let mut pages = drafts.list_pages("me", page, &option);
        let error = pages.next().await.unwrap_err();
        if missing {
            assert!(matches!(error, LarkError::MissingPageToken));
        } else {
            assert!(matches!(error, LarkError::RepeatedPageToken));
        }
        assert!(pages.next().await.unwrap().is_none());
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    for (i, req) in requests.iter().enumerate() {
        let token = if (2..4).contains(&i) {
            "next%2B%2F%3D+%25"
        } else {
            "start"
        };
        check(
            req,
            &format!(
                "GET /open-apis/mail/v1/user_mailboxes/me/drafts?page_size=100&page_token={token}"
            ),
            "user",
            None,
        );
    }
    server.abort();
}

#[tokio::test]
async fn draft_validation_precedes_io_and_writes_stop_on_failure() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(307, "Location: /redirect\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"private-expired"}"#),
        http_response(504, ""),
    ])
    .await;
    let client = client(addr);
    let drafts = client.mail().user_mailbox_draft;
    let option = user();
    let soon = time::OffsetDateTime::now_utc().unix_timestamp() + 299;
    let oversized = vec![0; 39_321_601];
    for err in [
        drafts.get("me", "..", None, &option).await.unwrap_err(),
        drafts.create("me", &[], &option).await.unwrap_err(),
        drafts.create("me", &oversized, &option).await.unwrap_err(),
        drafts
            .update("me", " ", b"body", &option)
            .await
            .unwrap_err(),
        drafts.update("me", "d", &[], &option).await.unwrap_err(),
        drafts.delete("me", ".", &option).await.unwrap_err(),
        drafts
            .send("me", "", MailDraftSendTime::Now, &option)
            .await
            .unwrap_err(),
        drafts
            .send("me", "d", MailDraftSendTime::At(soon), &option)
            .await
            .unwrap_err(),
        drafts
            .cancel_scheduled_send("me", " ", &option)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    for page in [
        PageQuery::new().page_size(0),
        PageQuery::new().page_size(101),
        PageQuery::new().page_token(""),
    ] {
        assert!(matches!(
            drafts.list("me", page, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    let err = drafts
        .send("me", "d", MailDraftSendTime::Now, &option)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. })
    ));
    let err = drafts
        .cancel_scheduled_send("me", "m", &option)
        .await
        .unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    assert!(matches!(err, LarkError::Api(e) if e.code == 99991663));
    assert!(matches!(
        drafts.create("me", b"body", &option).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    assert!(matches!(
        drafts.update("me", "d", b"body", &option).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    assert!(matches!(
        drafts.delete("me", "d", &option).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    assert_eq!(requests.lock().unwrap().len(), 5);
    server.abort();
}

#[tokio::test]
async fn mail_raw_redirect_and_bridge_token_rejection_stop_after_one_post() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(307, "Location: /redirect\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"private-echo"}"#),
    ])
    .await;
    let client = client(addr);
    let option = user();
    let req = ApiReq::new(
        http::Method::POST,
        "/open-apis/mail/v1/user_mailboxes/me/messages/send",
    );
    let err = client
        .raw_request_with_token(req, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(matches!(
        err,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. })
    ));
    let err = client
        .go_compatibility()
        .request(
            GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdDraftsByDraftIdSend,
            [("user_mailbox_id", "me"), ("draft_id", "private-id")],
            [] as [(&str, &str); 0],
            Some(ReqBody::Json(json!({"send_time":"2000000000"}).into())),
            &option,
        )
        .await
        .unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    assert!(matches!(err, LarkError::Api(e) if e.code == 99991663));
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn recall_distinguishes_acceptance_restrictions_and_unknown_status_without_polling() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"recall_status":"available"})),
        success(
            json!({"recall_status":"unavailable","recall_restriction_reason":"private-reason"}),
        ),
        success(json!({"recall_status":"unavailable"})),
        success(json!({"recall_status":"future"})),
        success(json!({})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client(addr);
    let sent = client.mail().user_mailbox_sent_message;
    let accepted = sent.recall("me", "m/邮%2F", &user()).await.unwrap();
    assert!(accepted.success());
    assert!(matches!(accepted.outcome(), MailRecallOutcome::Accepted));
    let blocked = sent
        .recall("a/b@example.com", "id", &tenant())
        .await
        .unwrap();
    assert!(!blocked.success());
    assert!(matches!(
        blocked.outcome(),
        MailRecallOutcome::Unavailable(Some("private-reason"))
    ));
    assert!(!format!("{blocked:?} {:?}", blocked.data).contains("private-"));
    let blocked = sent.recall("me", "id", &user()).await.unwrap();
    assert!(matches!(
        blocked.outcome(),
        MailRecallOutcome::Unavailable(None)
    ));
    for status in [Some("future"), None, None] {
        let response = sent.recall("me", "id", &user()).await.unwrap();
        assert!(!response.success());
        assert!(matches!(response.outcome(), MailRecallOutcome::Unknown));
        assert_eq!(
            response
                .data
                .as_ref()
                .and_then(|d| d.recall_status.as_deref()),
            status
        );
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    check(
        &requests[0],
        "POST /open-apis/mail/v1/user_mailboxes/me/messages/m%2F%E9%82%AE%252F/recall",
        "user",
        None,
    );
    check(
        &requests[1],
        "POST /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/messages/id/recall",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn recall_detail_retries_reads_and_preserves_partial_and_mailing_list_results() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!({"recall_status":"in_progress","processing_count":1})),
        success(json!({
            "recall_status":"done","recall_result":"some_fail",
            "success_count":1,"failure_count":1,"processing_count":0,
            "items":[
                {"recipient_address":"private@example.com","recipient_name":"private-name",
                 "status":"fail","fail_reason":"message_has_been_read","is_mailing_list":false},
                {"status":"future","is_mailing_list":true,"mailing_list_success_count":5,
                 "mailing_list_failure_count":0,"mailing_list_finish_percent":100}
            ]
        })),
    ])
    .await;
    let client = client(addr);
    let sent = client.mail().user_mailbox_sent_message;
    let progress = sent
        .get_recall_detail("a/b@example.com", "m%2F", &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(progress.recall_status.as_deref(), Some("in_progress"));
    assert_eq!(progress.processing_count, Some(1));
    assert_eq!(progress.failure_count, None);
    assert!(progress.items.is_none());
    let response = sent.get_recall_detail("me", "id", &user()).await.unwrap();
    assert!(!format!("{response:?} {:?}", response.data).contains("private"));
    let data = response.data.unwrap();
    assert_eq!(data.recall_status.as_deref(), Some("done"));
    assert_eq!(data.recall_result.as_deref(), Some("some_fail"));
    assert_eq!(
        (
            data.success_count,
            data.failure_count,
            data.processing_count
        ),
        (Some(1), Some(1), Some(0))
    );
    let items = data.items.unwrap();
    assert_eq!(items.len(), 2);
    assert!(!format!("{items:?}").contains("private"));
    assert_eq!(
        items[0].recipient_address.as_deref(),
        Some("private@example.com")
    );
    assert_eq!(items[0].recipient_name.as_deref(), Some("private-name"));
    assert_eq!(items[0].status.as_deref(), Some("fail"));
    assert_eq!(
        items[0].fail_reason.as_deref(),
        Some("message_has_been_read")
    );
    assert_eq!(items[0].is_mailing_list, Some(false));
    assert_eq!(items[0].mailing_list_success_count, None);
    assert_eq!(items[1].status.as_deref(), Some("future"));
    assert_eq!(items[1].is_mailing_list, Some(true));
    assert_eq!(items[1].mailing_list_success_count, Some(5));
    assert_eq!(items[1].mailing_list_failure_count, Some(0));
    assert_eq!(items[1].mailing_list_finish_percent, Some(100));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for req in &requests[..2] {
        check(
            req,
            "GET /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/messages/m%252F/recall",
            "tenant",
            None,
        );
    }
    check(
        &requests[2],
        "GET /open-apis/mail/v1/user_mailboxes/me/messages/id/recall",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn recall_never_replays_after_timeout_redirect_or_managed_token_rejection() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response_with_headers(307, "Location: /redirect\r\n", ""),
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        http_response(401, r#"{"code":99991663,"msg":"private-expired"}"#),
    ])
    .await;
    let client = client(addr);
    let sent = client.mail().user_mailbox_sent_message;
    assert!(matches!(
        sent.recall("me", "id", &user()).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    let err = sent.recall("me", "id", &user()).await.unwrap_err();
    assert!(matches!(
        err,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. })
    ));
    let err = sent
        .recall("a@example.com", "id", &RequestOption::default())
        .await
        .unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    assert!(matches!(err, LarkError::Api(e) if e.code == 99991663));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[2].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal"));
    check(
        &requests[3],
        "POST /open-apis/mail/v1/user_mailboxes/a@example.com/messages/id/recall",
        "managed",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn thread_writes_accept_empty_objects_null_and_missing_data() {
    let replies = [
        r#"{"code":0,"msg":"private-ok","data":{}}"#,
        r#"{"code":0,"data":null}"#,
        r#"{"code":0}"#,
    ];
    let (addr, server, requests) = mock_server_with_requests(
        replies
            .into_iter()
            .flat_map(|body| vec![http_response(200, body); 4])
            .collect(),
    )
    .await;
    let client = client(addr);
    let threads = client.mail().user_mailbox_thread;
    let changes = MailMessageChanges::new().add_folder("ARCHIVED");
    for expected in [Some(()), None, None] {
        for response in [
            threads.modify("me", "t", &changes, &user()).await.unwrap(),
            threads.trash("me", "t", &user()).await.unwrap(),
        ] {
            assert!(response.success());
            assert_eq!(response.data, expected);
            assert!(!format!("{response:?}").contains("private-"));
        }
        let modified = threads
            .batch_modify(
                "me",
                &BatchModifyUserMailboxThreadReqBody {
                    thread_ids: vec!["t".into()],
                    add_folder: Some("ARCHIVED".into()),
                    ..Default::default()
                },
                &user(),
            )
            .await
            .unwrap();
        assert!(modified.success());
        assert_eq!(modified.data, expected);
        let trashed = threads
            .batch_trash(
                "me",
                &BatchTrashUserMailboxThreadReqBody {
                    thread_ids: vec!["t".into()],
                },
                &user(),
            )
            .await
            .unwrap();
        assert!(trashed.success());
        assert_eq!(trashed.data, expected);
        assert!(!format!("{modified:?} {trashed:?}").contains("private-"));
    }
    assert_eq!(requests.lock().unwrap().len(), 12);
    server.abort();
}

#[tokio::test]
async fn single_thread_actions_encode_each_id_once_and_trash_without_a_body() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let threads = client.mail().user_mailbox_thread;
    let mailbox = "a/b@example.com";
    let id = "t/邮%2F";
    let changes = MailMessageChanges::new()
        .add_label_ids(&["FLAGGED", "custom"])
        .remove_label_ids(&["UNREAD"])
        .add_folder("ARCHIVED");
    threads
        .modify(mailbox, id, &changes, &tenant())
        .await
        .unwrap();
    threads.trash(mailbox, id, &tenant()).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "POST /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/threads/t%2F%E9%82%AE%252F/modify",
        "tenant",
        Some(json!({
            "add_label_ids":["FLAGGED","custom"],
            "remove_label_ids":["UNREAD"],
            "add_folder":"ARCHIVED"
        })),
    );
    check(
        &requests[1],
        "POST /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/threads/t%2F%E9%82%AE%252F/trash",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn mail_management_writes_do_not_replay_and_leave_neighboring_routes_alone() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(504, "")]).await;
    let client = client(addr);
    for err in all_management_errors(&client, "me", &user()).await {
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
        ));
    }
    assert_eq!(requests.lock().unwrap().len(), MANAGEMENT_CALLS);
    let neighbors = [
        (http::Method::POST, "messages/id/modify"),
        (http::Method::PUT, "messages/more/id/modify"),
        (http::Method::PUT, "drafts/id"),
        (http::Method::GET, "folders"),
        (http::Method::GET, "labels"),
        (http::Method::POST, "folders/id"),
        (http::Method::POST, "labels/other"),
        (http::Method::PATCH, "folders/id"),
        (http::Method::DELETE, "folders/id"),
        (http::Method::POST, "messages/batch_get"),
        (http::Method::GET, "threads/id"),
        (http::Method::PUT, "threads/id/modify"),
        (http::Method::POST, "threads/id/more/trash"),
        (http::Method::POST, "threads//modify"),
    ];
    let expected = MANAGEMENT_CALLS + neighbors.len() * 3;
    for (method, path) in neighbors {
        let req = ApiReq::new(
            method,
            format!("/open-apis/mail/v1/user_mailboxes/me/{path}"),
        );
        let err = client
            .raw_request_with_token(req, AccessTokenType::User, &user())
            .await
            .unwrap_err();
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
        ));
    }
    assert_eq!(requests.lock().unwrap().len(), expected);
    server.abort();
}

// Message and thread writes use all three APIs. Folder and label creation
// each have a raw route and either a typed method or a bridge endpoint.
const MANAGEMENT_ROUTES: usize = 8;
const MANAGEMENT_CALLS: usize = MANAGEMENT_ROUTES * 3 + 4;

async fn all_management_errors(
    client: &LarkClient,
    mailbox: &str,
    option: &RequestOption,
) -> Vec<LarkError> {
    let mut errors = Vec::from(management_errors(client, mailbox, option).await);
    let mut folder = Folder::default();
    folder.name = Some("private-folder".into());
    errors.push(
        client
            .mail()
            .user_mailbox_folder
            .create(mailbox, &folder, option)
            .await
            .unwrap_err(),
    );
    let mut request = ApiReq::new(
        http::Method::POST,
        format!("/gateway/open-apis/mail/v1/user_mailboxes/{mailbox}/extra/../folders/"),
    );
    request.supported_access_token_types = vec![AccessTokenType::Tenant, AccessTokenType::User];
    request.body = Some(ReqBody::json(&folder).unwrap());
    errors.push(
        client
            .raw_request_typed::<serde_json::Value>(&request, option)
            .await
            .unwrap_err(),
    );
    let endpoints = [
        GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdLabels,
        GoCompatibilityEndpoint::PutMailV1UserMailboxesByUserMailboxIdMessagesByMessageIdModify,
        GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdMessagesByMessageIdTrash,
        GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdMessagesBatchModify,
        GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdMessagesBatchTrash,
        GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdThreadsByThreadIdModify,
        GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdThreadsByThreadIdTrash,
        GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdThreadsBatchModify,
        GoCompatibilityEndpoint::PostMailV1UserMailboxesByUserMailboxIdThreadsBatchTrash,
    ];
    for endpoint in endpoints {
        let meta = endpoint.meta();
        let mut params = vec![("user_mailbox_id", mailbox)];
        if meta.path.contains(":message_id") {
            params.push(("message_id", "private-id/a"));
        }
        if meta.path.contains(":thread_id") {
            params.push(("thread_id", "private-thread/a"));
        }
        let body = if meta.path.ends_with("/labels") {
            Some(ReqBody::Json(
                json!({"label":{"name":"private-label"}}).into(),
            ))
        } else if meta.path.ends_with("/modify") {
            Some(ReqBody::Json(json!({"add_folder":"private-folder"}).into()))
        } else {
            None
        };
        errors.push(
            client
                .go_compatibility()
                .request(
                    endpoint,
                    params,
                    [] as [(&str, &str); 0],
                    body.clone(),
                    option,
                )
                .await
                .unwrap_err(),
        );
        let path = meta
            .path
            .replace(":user_mailbox_id", &format!("{mailbox}/extra/%2e%2e"))
            .replace(":message_id", "private-id%2Fa")
            .replace(":thread_id", "private-thread%2Fa");
        let mut req = ApiReq::new(meta.method, format!("/gateway{path}/"));
        req.body = body;
        req.supported_access_token_types = meta.supported_access_token_types.to_vec();
        errors.push(
            client
                .raw_request_typed::<serde_json::Value>(&req, option)
                .await
                .unwrap_err(),
        );
    }
    errors
}

#[tokio::test]
async fn message_actions_use_message_ids_and_send_exactly_one_batch() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0,"msg":"private-ok","data":{}}"#),
        http_response(200, r#"{"code":0,"data":null}"#),
        http_response(200, r#"{"code":0}"#),
        success(json!({})),
    ])
    .await;
    let client = client(addr);
    let messages = client.mail().user_mailbox_message;
    let mailbox = "a/b@example.com";
    let decline = MailMessageChanges::new().remove_label_ids(&["READ_RECEIPT_REQUEST"]);
    let response = messages
        .modify("me", "m/邮%2F", &decline, &user())
        .await
        .unwrap();
    assert!(response.success());
    assert_eq!(response.data, Some(()));
    assert!(!format!("{response:?}").contains("private-"));
    let move_and_flag = MailMessageChanges::new()
        .add_label_ids(&["FLAGGED", "custom"])
        .remove_label_ids(&["UNREAD"])
        .add_folder("ARCHIVED");
    let batch = messages
        .batch_modify(mailbox, &["b", "a/1"], &move_and_flag, &tenant())
        .await
        .unwrap();
    assert!(batch.success());
    assert_eq!(batch.data, None);
    assert!(
        messages
            .trash(mailbox, "m/1%2F", &tenant())
            .await
            .unwrap()
            .success()
    );
    let ids: Vec<_> = (0..21).map(|n| format!("id-{n}")).collect();
    let refs: Vec<_> = ids.iter().map(String::as_str).collect();
    assert!(
        messages
            .batch_trash("me", &refs, &user())
            .await
            .unwrap()
            .success()
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "PUT /open-apis/mail/v1/user_mailboxes/me/messages/m%2F%E9%82%AE%252F/modify",
        "user",
        Some(json!({"remove_label_ids":["READ_RECEIPT_REQUEST"]})),
    );
    check(
        &requests[1],
        "POST /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/messages/batch_modify",
        "tenant",
        Some(
            json!({"message_ids":["b","a/1"], "add_label_ids":["FLAGGED","custom"],"remove_label_ids":["UNREAD"],"add_folder":"ARCHIVED"}),
        ),
    );
    check(
        &requests[2],
        "POST /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/messages/m%2F1%252F/trash",
        "tenant",
        None,
    );
    check(
        &requests[3],
        "POST /open-apis/mail/v1/user_mailboxes/me/messages/batch_trash",
        "user",
        Some(json!({"message_ids":ids})),
    );
    server.abort();
}

#[tokio::test]
async fn message_and_thread_actions_validate_before_token_lookup_or_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let messages = client.mail().user_mailbox_message;
    let threads = client.mail().user_mailbox_thread;
    let option = RequestOption::default();
    let mailbox = "user@example.com";
    let change = MailMessageChanges::new().add_folder("INBOX");
    for invalid in [
        MailMessageChanges::new().add_label_ids(&[]),
        MailMessageChanges::new().remove_label_ids(&[" "]),
        MailMessageChanges::new().add_label_ids(&["", "custom"]),
        MailMessageChanges::new()
            .add_label_ids(&["private-label"])
            .remove_label_ids(&["private-label"]),
        MailMessageChanges::new().add_folder(" "),
        MailMessageChanges::new().add_folder("Trash"),
    ] {
        for err in [
            threads
                .modify(mailbox, "id", &invalid, &option)
                .await
                .unwrap_err(),
            messages
                .modify(mailbox, "id", &invalid, &option)
                .await
                .unwrap_err(),
            messages
                .batch_modify(mailbox, &["id"], &invalid, &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
            assert!(!format!("{err:?}").contains("private-"));
        }
    }
    for id in ["", " ", ".", ".."] {
        for err in [
            threads
                .modify(mailbox, id, &change, &option)
                .await
                .unwrap_err(),
            threads.trash(mailbox, id, &option).await.unwrap_err(),
            messages
                .modify(mailbox, id, &change, &option)
                .await
                .unwrap_err(),
            messages.trash(mailbox, id, &option).await.unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    for ids in [&[][..], &["id", " "]] {
        for result in [
            messages.batch_modify(mailbox, ids, &change, &option).await,
            messages.batch_trash(mailbox, ids, &option).await,
        ] {
            assert!(matches!(result, Err(LarkError::IllegalParam(_))));
        }
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

async fn management_errors(
    client: &LarkClient,
    mailbox: &str,
    option: &RequestOption,
) -> [LarkError; MANAGEMENT_ROUTES] {
    let mail = client.mail();
    let messages = mail.user_mailbox_message;
    let threads = mail.user_mailbox_thread;
    let changes = MailMessageChanges::new().add_folder("private-folder");
    let modify = BatchModifyUserMailboxThreadReqBody {
        thread_ids: vec!["private-thread".into()],
        add_folder: Some("private-folder".into()),
        ..Default::default()
    };
    let trash = BatchTrashUserMailboxThreadReqBody {
        thread_ids: vec!["private-thread".into()],
    };
    assert!(!format!("{modify:?} {trash:?}").contains("private-"));
    [
        messages
            .modify(mailbox, "private-id", &changes, option)
            .await
            .unwrap_err(),
        messages
            .trash(mailbox, "private-id", option)
            .await
            .unwrap_err(),
        messages
            .batch_modify(mailbox, &["private-id"], &changes, option)
            .await
            .unwrap_err(),
        messages
            .batch_trash(mailbox, &["private-id"], option)
            .await
            .unwrap_err(),
        threads
            .modify(mailbox, "private-thread", &changes, option)
            .await
            .unwrap_err(),
        threads
            .trash(mailbox, "private-thread", option)
            .await
            .unwrap_err(),
        threads
            .batch_modify(mailbox, &modify, option)
            .await
            .unwrap_err(),
        threads
            .batch_trash(mailbox, &trash, option)
            .await
            .unwrap_err(),
    ]
}

#[tokio::test]
async fn mail_writes_stop_on_redirect_token_rejection_and_malformed_envelopes() {
    let redirect = http_response_with_headers(307, "Location: /redirect\r\n", "");
    let token = http_response(
        200,
        r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
    );
    let rejected = http_response_with_headers(
        401,
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        r#"{"code":99991663,"msg":"private-echo"}"#,
    );
    let malformed = http_response(200, r#"{"code":0,"data":{"private-key":"private-value"}"#);
    let mut replies = vec![redirect; MANAGEMENT_CALLS];
    replies.push(token);
    replies.extend(vec![rejected; MANAGEMENT_CALLS]);
    replies.extend(vec![malformed; MANAGEMENT_ROUTES]);
    let expected = replies.len();
    let (addr, server, requests) = mock_server_with_requests(replies).await;
    let client = client(addr);
    for err in all_management_errors(&client, "me", &user()).await {
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. })
        ));
    }
    let option = RequestOption::default();
    for err in all_management_errors(&client, "a@example.com", &option).await {
        assert!(!format!("{err:?} {err}").contains("private-"));
        let LarkError::Api(error) = err else {
            panic!("expected token rejection");
        };
        assert_eq!(error.code, 99991663);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    for err in management_errors(&client, "me", &user()).await {
        assert!(matches!(err, LarkError::Transport(_)));
        assert!(!format!("{err:?} {err}").contains("private-"));
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), expected);
    assert!(
        requests[MANAGEMENT_CALLS]
            .starts_with("POST /open-apis/auth/v3/tenant_access_token/internal")
    );
    server.abort();
}

#[tokio::test]
async fn mail_writes_preserve_business_errors_on_http_success() {
    let rejection = http_response(
        200,
        r#"{"code":9191,"msg":"private-echo","data":{"private-key":42}}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![rejection]).await;
    let client = client(addr);
    for err in all_management_errors(&client, "me", &user()).await {
        assert!(!format!("{err:?} {err}").contains("private-"));
        assert!(matches!(err, LarkError::Api(e) if e.code == 9191));
    }
    assert_eq!(requests.lock().unwrap().len(), MANAGEMENT_CALLS);
    server.abort();
}

#[tokio::test]
async fn mailbox_folders_encode_ids_once_and_preserve_the_filter_and_body() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"folder":{"id":"private-folder","name":"private-name"}})),
        http_response(504, ""),
        success(json!({"items":[{"id":"private-folder","unread_message_count":0}]})),
        success(json!({"items":[]})),
        http_response(200, r#"{"code":0,"msg":"private-ok"}"#),
    ])
    .await;
    let client = client(addr);
    let folders = client.mail().user_mailbox_folder;
    let mailbox = "a/b@example.com";
    let id = "f/邮%2F";
    let mut folder = Folder::default();
    folder.name = Some("private-name".into());
    folder.parent_folder_id = Some("0".into());
    let created = folders.create(mailbox, &folder, &tenant()).await.unwrap();
    let listed = folders.list(mailbox, Some(2), &tenant()).await.unwrap();
    let all = folders.list("me", None, &user()).await.unwrap();
    let patched = folders.patch(mailbox, id, &folder, &user()).await.unwrap();
    let deleted = folders.delete(mailbox, id, &tenant()).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    let body = json!({"name":"private-name","parent_folder_id":"0"});
    check(
        &requests[0],
        "POST /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/folders",
        "tenant",
        Some(body.clone()),
    );
    for request in &requests[1..3] {
        check(
            request,
            "GET /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/folders?folder_type=2",
            "tenant",
            None,
        );
    }
    check(
        &requests[3],
        "GET /open-apis/mail/v1/user_mailboxes/me/folders",
        "user",
        None,
    );
    check(
        &requests[4],
        "PATCH /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/folders/f%2F%E9%82%AE%252F",
        "user",
        Some(body),
    );
    check(
        &requests[5],
        "DELETE /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/folders/f%2F%E9%82%AE%252F",
        "tenant",
        None,
    );
    assert!(
        !format!("{folder:?} {created:?} {listed:?} {patched:?} {deleted:?}").contains("private-")
    );
    let created = created.data.unwrap().folder.unwrap();
    let items = listed.data.unwrap().items;
    assert_eq!(created.id.as_deref(), Some("private-folder"));
    assert_eq!(items[0].unread_message_count, Some(0));
    assert!(all.data.unwrap().items.is_empty());
    assert!(!format!("{created:?} {items:?}").contains("private-"));
    server.abort();
}

#[tokio::test]
async fn raw_folder_and_label_creation_preserve_original_http_responses() {
    let body = r#"{"code":9499,"msg":"private-echo"}"#;
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(403, body)]).await;
    let client = client(addr);
    for resource in ["folders", "labels"] {
        let req = ApiReq::new(
            http::Method::POST,
            format!("/open-apis/mail/v1/user_mailboxes/me/{resource}"),
        );
        let response = client
            .raw_request_with_token(req, AccessTokenType::User, &user())
            .await
            .unwrap();
        assert_eq!(response.status_code, 403);
        assert_eq!(response.raw_body, body.as_bytes());
    }
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

// Twelve typed calls, their raw equivalents and three reads via the bridge.
const MAILBOX_PREFERENCE_CALLS: usize = 12 * 2 + 3;

async fn personal_mail_write_errors(
    client: &LarkClient,
    mailbox: &str,
    option: &RequestOption,
) -> Vec<LarkError> {
    let mail = client.mail();
    let mut errors = Vec::new();
    for resource in [
        mail.user_mailbox_allow_sender,
        mail.user_mailbox_blocked_sender,
    ] {
        errors.push(
            resource
                .batch_create(mailbox, &[UserSenderItem::domain("private-sender")], option)
                .await
                .unwrap_err(),
        );
        errors.push(
            resource
                .batch_remove(mailbox, &["private-sender"], option)
                .await
                .unwrap_err(),
        );
    }
    let update = MailAutoReplyUpdate::new(true).content_html("private-html");
    errors.push(
        mail.user_mailbox_setting
            .update_auto_reply(mailbox, &update, option)
            .await
            .unwrap_err(),
    );
    errors
}

async fn personal_mail_errors(
    client: &LarkClient,
    mailbox: &str,
    option: &RequestOption,
) -> Vec<LarkError> {
    let mut errors = personal_mail_write_errors(client, mailbox, option).await;
    let mail = client.mail();
    for resource in [
        mail.user_mailbox_allow_sender,
        mail.user_mailbox_blocked_sender,
    ] {
        errors.push(
            resource
                .list(
                    mailbox,
                    Some("private-keyword"),
                    PageQuery::new().page_token("private-page"),
                    option,
                )
                .await
                .unwrap_err(),
        );
    }
    let settings = mail.user_mailbox_setting;
    errors.push(settings.get_auto_reply(mailbox, option).await.unwrap_err());
    errors.push(
        settings
            .download_url_auto_reply_image(mailbox, &["private-key"], option)
            .await
            .unwrap_err(),
    );
    errors
}

#[tokio::test]
async fn mailbox_folder_and_label_reads_keep_unread_counts_and_encode_each_id_once() {
    let label = json!({"id":"private-id","name":"private-name","background_color":"future","messages_unread":0});
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"folder":{"id":"private-folder","parent_folder_id":"parent","folder_type":2,"unread_message_count":4,"unread_thread_count":3}})),
        success(json!({"label":label})),
        success(json!({"items":[label]})),
    ]).await;
    let client = client(addr);
    let mail = client.mail();
    let mailbox = "a/b@example.com";
    let id = "x/中%2F";
    let folder = mail
        .user_mailbox_folder
        .get(mailbox, id, &tenant())
        .await
        .unwrap()
        .data
        .unwrap()
        .folder
        .unwrap();
    let detail = mail
        .user_mailbox_label
        .get("me", id, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .label
        .unwrap();
    let labels = mail
        .user_mailbox_label
        .list(mailbox, &tenant())
        .await
        .unwrap()
        .data
        .unwrap()
        .items;
    assert!(!format!("{folder:?} {detail:?} {labels:?}").contains("private-"));
    assert_eq!(folder.parent_folder_id.as_deref(), Some("parent"));
    assert_eq!(folder.folder_type, Some(2));
    assert_eq!(folder.unread_message_count, Some(4));
    assert_eq!(folder.unread_thread_count, Some(3));
    assert_eq!(detail.messages_unread, Some(0));
    assert_eq!(detail.background_color.as_deref(), Some("future"));
    assert_eq!(labels[0].name.as_deref(), Some("private-name"));
    assert_eq!(labels[0].id, detail.id);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/folders/x%2F%E4%B8%AD%252F",
        "tenant",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/mail/v1/user_mailboxes/me/labels/x%2F%E4%B8%AD%252F",
        "user",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/labels",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn sender_batches_distinguish_address_and_domain_and_keep_partial_failures() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(
            json!({"failed_items":[{"sender":"private.example","reason_code":"CONFLICT_BLOCK"}]}),
        ),
        success(json!({"failed_items":[]})),
        success(json!({"failed_items":[]})),
        success(json!({"failed_items":[{"sender":"private@example.com","reason_code":"FUTURE"}]})),
    ])
    .await;
    let client = client(addr);
    let mail = client.mail();
    let senders = ["private@example.com", "private.example"];
    let items = [
        UserSenderItem::address(senders[0]),
        UserSenderItem::domain(senders[1]),
    ];
    let mut failures = vec![];
    for resource in [
        mail.user_mailbox_allow_sender,
        mail.user_mailbox_blocked_sender,
    ] {
        let added = resource.batch_create("me", &items, &user()).await.unwrap();
        let removed = resource
            .batch_remove("a/b@example.com", &senders, &user())
            .await
            .unwrap();
        assert!(added.success() && removed.success());
        assert!(!format!("{added:?} {removed:?} {items:?}").contains("private"));
        failures.extend(added.data.unwrap().failed_items);
        failures.extend(removed.data.unwrap().failed_items);
    }
    assert_eq!(failures.len(), 2);
    assert_eq!(failures[0].sender.as_deref(), Some(senders[1]));
    assert_eq!(failures[0].reason_code.as_deref(), Some("CONFLICT_BLOCK"));
    assert_eq!(failures[1].reason_code.as_deref(), Some("FUTURE"));
    assert!(!format!("{failures:?}").contains("private"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for (pair, list) in requests
        .as_chunks::<2>()
        .0
        .iter()
        .zip(["allow_senders", "blocked_senders"])
    {
        check(
            &pair[0],
            &format!("POST /open-apis/mail/v1/user_mailboxes/me/{list}/batch_create"),
            "user",
            Some(
                json!({"items":[{"sender":senders[0],"sender_type":1},{"sender":senders[1],"sender_type":2}]}),
            ),
        );
        check(
            &pair[1],
            &format!(
                "POST /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/{list}/batch_remove"
            ),
            "user",
            Some(json!({"senders":senders})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn sender_pages_keep_filter_cursor_and_limit_and_stop_on_stalled_cursor() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504,""),
        success(json!({"items":[{"sender":"private@example.com"}],"page_token":"next+/=","has_more":true})),
        success(json!({"items":[{"sender":"private.example"}],"page_token":"last","has_more":true})),
        success(json!({"items":[],"has_more":false})),
        success(json!({"items":[{"sender":"a"}],"page_token":"stuck","has_more":true})),
    ]).await;
    let client = client(addr);
    let mail = client.mail();
    let option = user();
    let page = PageQuery::new().page_size(1).page_token("res%2F");
    let mut senders = mail
        .user_mailbox_allow_sender
        .list_by_iterator("me", Some("pri+"), page, &option)
        .limit(2);
    assert!(requests.lock().unwrap().is_empty());
    let first = senders.next().await.unwrap().unwrap();
    assert_eq!(first.sender.as_deref(), Some("private@example.com"));
    assert!(!format!("{first:?}").contains("private"));
    assert_eq!(senders.next_page_token(), Some("next+/="));
    assert_eq!(
        senders.next().await.unwrap().unwrap().sender.as_deref(),
        Some("private.example")
    );
    assert!(senders.next().await.unwrap().is_none());
    assert_eq!(senders.next_page_token(), Some("last"));
    let blocked = mail.user_mailbox_blocked_sender;
    let empty = blocked
        .list("me", Some(""), PageQuery::new(), &option)
        .await
        .unwrap();
    assert!(empty.data.unwrap().items.is_empty());
    let mut stalled = blocked
        .list_by_iterator("me", None, PageQuery::new(), &option)
        .page_token("stuck");
    assert!(stalled.next().await.is_err());
    assert!(stalled.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    for request in &requests[..2] {
        check(
            request,
            "GET /open-apis/mail/v1/user_mailboxes/me/allow_senders?keyword=pri%2B&page_size=1&page_token=res%252F",
            "user",
            None,
        );
    }
    check(
        &requests[2],
        "GET /open-apis/mail/v1/user_mailboxes/me/allow_senders?keyword=pri%2B&page_size=1&page_token=next%2B%2F%3D",
        "user",
        None,
    );
    check(
        &requests[3],
        "GET /open-apis/mail/v1/user_mailboxes/me/blocked_senders?keyword=",
        "user",
        None,
    );
    check(
        &requests[4],
        "GET /open-apis/mail/v1/user_mailboxes/me/blocked_senders?page_token=stuck",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn automatic_reply_preserves_wire_types_and_looks_up_links_without_fetching_images() {
    let image = json!({"file_key":"a+/=","image_name":"private.png","cid":"private-image","file_size":"1234"});
    let mut data = json!({
        "enabled":true,"content_html":"<img src='cid:private-image'>",
        "start_time":"0","end_time":"1787068799999","time_zone":"-18000",
        "only_send_to_tenant":false,"images":[image]
    });
    let body = data.clone();
    data["content_summary"] = json!("private-summary");
    data["last_updated_time"] = json!("1786723200000");
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(data.clone()),
        success(data),
        success(json!({"download_urls":[{"attachment_id":"a+/=","download_url":"https://files.invalid/private"}],
            "failed_reasons":[{"attachment_id":"b","reason":"private-reason"}]})),
        success(json!({"enabled":false})),
    ]).await;
    let client = client(addr);
    let settings = client.mail().user_mailbox_setting;
    let mailbox = "a/b@example.com";
    let option = user();
    let current = settings
        .get_auto_reply(mailbox, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(current.content_summary.as_deref(), Some("private-summary"));
    assert_eq!(current.last_updated_time.as_deref(), Some("1786723200000"));
    assert_eq!(current.images[0].file_size.as_deref(), Some("1234"));
    assert!(!format!("{current:?} {:?}", current.images).contains("private"));
    let update = MailAutoReplyUpdate::new(true)
        .content_html("<img src='cid:private-image'>")
        .start_time(0)
        .end_time(1_787_068_799_999)
        .time_zone(-18_000)
        .only_send_to_tenant(false)
        .images(current.images);
    let saved = settings
        .update_auto_reply(mailbox, &update, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(saved.enabled, Some(true));
    assert_eq!(saved.only_send_to_tenant, Some(false));
    assert_eq!(saved.start_time.as_deref(), Some("0"));
    assert_eq!(saved.time_zone.as_deref(), Some("-18000"));
    let links = settings
        .download_url_auto_reply_image("me", &["a+/=", "b"], &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        links.download_urls[0].download_url.as_deref(),
        Some("https://files.invalid/private")
    );
    assert_eq!(
        links.failed_reasons[0].reason.as_deref(),
        Some("private-reason")
    );
    assert!(!format!("{saved:?} {update:?} {links:?}").contains("private"));
    let disabled = MailAutoReplyUpdate::new(false);
    assert_eq!(json!(disabled), json!({"enabled":false}));
    settings
        .update_auto_reply("me", &disabled.images(Vec::new()), &option)
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "GET /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/settings/auto_reply",
        "user",
        None,
    );
    check(
        &requests[1],
        "PUT /open-apis/mail/v1/user_mailboxes/a%2Fb@example.com/settings/auto_reply",
        "user",
        Some(body),
    );
    check(
        &requests[2],
        "GET /open-apis/mail/v1/user_mailboxes/me/settings/auto_reply/images/download_url?file_keys=a%2B%2F%3D&file_keys=b",
        "user",
        None,
    );
    check(
        &requests[3],
        "PUT /open-apis/mail/v1/user_mailboxes/me/settings/auto_reply",
        "user",
        Some(json!({"enabled":false,"images":[]})),
    );
    server.abort();
}

#[tokio::test]
async fn personal_mail_validates_batch_limits_settings_and_credentials_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mail = client.mail();
    let option = user();
    for invalid in [tenant(), RequestOption::default()] {
        for err in personal_mail_errors(&client, "a@example.com", &invalid).await {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    let resource = mail.user_mailbox_allow_sender;
    for senders in [&[][..], &["a", " "], &["a"; 101]] {
        let items: Vec<_> = senders
            .iter()
            .copied()
            .map(UserSenderItem::domain)
            .collect();
        assert!(matches!(
            resource.batch_create("me", &items, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            resource.batch_remove("me", senders, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for page in [
        PageQuery::new().page_size(0),
        PageQuery::new().page_size(101),
        PageQuery::new().page_token(""),
    ] {
        assert!(matches!(
            resource.list("me", None, page, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let settings = mail.user_mailbox_setting;
    for keys in [&[][..], &["a", " "], &["a"; 21]] {
        assert!(matches!(
            settings
                .download_url_auto_reply_image("me", keys, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for update in [
        MailAutoReplyUpdate::new(true),
        MailAutoReplyUpdate::new(true).content_html(" "),
    ] {
        assert!(matches!(
            settings.update_auto_reply("me", &update, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn personal_mail_writes_are_single_attempt_for_typed_and_raw_requests() {
    let redirect = http_response_with_headers(307, "Location: /redirect\r\n", "");
    let timeout = http_response(504, "");
    let rejected = http_response(401, r#"{"code":99991663,"msg":"private-echo"}"#);
    let mut replies = vec![redirect; 10];
    replies.extend(vec![rejected; 10]);
    replies.extend(vec![timeout; 10]);
    let (addr, server, requests) = mock_server_with_requests(replies).await;
    let client = client(addr);
    let option = user();
    for status in [307, 401, 504] {
        let mut errors = personal_mail_write_errors(&client, "me", &option).await;
        for (method, action) in [
            (http::Method::POST, "allow_senders/batch_create"),
            (http::Method::POST, "allow_senders/batch_remove"),
            (http::Method::POST, "blocked_senders/batch_create"),
            (http::Method::POST, "blocked_senders/batch_remove"),
            (http::Method::PUT, "settings/auto_reply"),
        ] {
            let req = ApiReq::new(
                method,
                format!("/gateway/open-apis/mail/v1/user_mailboxes/me/{action}/"),
            );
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
            assert!(!format!("{err:?}").contains("private-"));
            match status {
                307 => assert!(matches!(
                    err,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 307,
                        ..
                    })
                )),
                401 => assert!(matches!(err,LarkError::Api(e) if e.code == 99991663)),
                _ => assert!(matches!(
                    err,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                )),
            }
        }
    }
    assert_eq!(requests.lock().unwrap().len(), 30);
    server.abort();
}

#[tokio::test]
async fn mailbox_management_requires_user_identity_for_me_before_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let mail = client.mail();
    for option in [tenant(), RequestOption::default()] {
        for err in [
            mail.user_mailbox
                .accessible_mailboxes("me", &option)
                .await
                .unwrap_err(),
            mail.user_mailbox_label
                .delete("me", "label", &option)
                .await
                .unwrap_err(),
            mail.user_mailbox_message
                .list_thread_message("me", "thread", &Default::default(), &option)
                .await
                .unwrap_err(),
            mail.user_mailbox_setting
                .send_as("me", &option)
                .await
                .unwrap_err(),
            mail.user_mailbox_template()
                .get("me", "template", &option)
                .await
                .unwrap_err(),
            mail.user_mailbox_template()
                .list("me", &option)
                .await
                .unwrap_err(),
            mail.user_mailbox_template()
                .delete("me", "template", &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    assert!(requests.lock().unwrap().is_empty());
    mail.user_mailbox_template()
        .list("me", &user())
        .await
        .unwrap();
    mail.user_mailbox_template()
        .list("example@example.invalid", &tenant())
        .await
        .unwrap();
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn template_writes_redact_identifiers_and_payloads_on_every_request_api() {
    use larksuite_oapi_sdk_rs::service::mail::{Template, UpdateUserMailboxTemplateReqBody};

    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let rejected = http_response_with_headers(
        200,
        "X-Request-Id: safe-id\r\nContent-Type: application/json\r\n",
        r#"{"code":7654,"msg":"private-echo","data":"private-bad"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![rejected; 4]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = user();
    let mailbox = "private-mail@example.invalid";
    let id = "private-template";
    let mut template = Template::default();
    template.template_content = Some("private-content".into());
    let mut body = UpdateUserMailboxTemplateReqBody::default();
    body.template = Some(template);
    let mut raw = ApiReq::new(
        http::Method::PUT,
        format!("/open-apis/mail/v1/user_mailboxes/{mailbox}/templates/{id}"),
    );
    raw.body = Some(ReqBody::json(&body).unwrap());
    for err in [
        client
            .mail()
            .user_mailbox
            .profile(mailbox, &option)
            .await
            .unwrap_err(),
        client
            .mail()
            .user_mailbox_template()
            .update(mailbox, id, &body, &option)
            .await
            .unwrap_err(),
        client
            .raw_request_typed_with_token::<serde_json::Value>(
                raw.clone(),
                AccessTokenType::User,
                &option,
            )
            .await
            .unwrap_err(),
        client
            .go_compatibility()
            .request(
                GoCompatibilityEndpoint::PutMailV1UserMailboxesByUserMailboxIdTemplatesByTemplateId,
                [("user_mailbox_id", mailbox), ("template_id", id)],
                [] as [(&str, &str); 0],
                raw.body,
                &option,
            )
            .await
            .unwrap_err(),
    ] {
        assert!(!format!("{err:?} {err}").contains("private-"));
        assert!(
            matches!(err, LarkError::Api(e) if e.code == 7654 && e.error.as_ref().and_then(|v| v.log_id.as_deref()) == Some("safe-id"))
        );
    }
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 4);
    let logs = String::from_utf8(LOGS.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("user_mailboxes/:user_mailbox_id/templates/:template_id"));
    assert!(logs.contains("user_mailboxes/:user_mailbox_id/profile"));
    assert!(!logs.contains("private-"));
}
