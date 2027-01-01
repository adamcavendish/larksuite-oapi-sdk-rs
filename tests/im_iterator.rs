mod common;

use common::{check, http_response, mock_server, mock_server_with_requests};

use larksuite_oapi_sdk_rs::LarkClient;
use larksuite_oapi_sdk_rs::error::LarkError;
use larksuite_oapi_sdk_rs::req::RequestOption;
use larksuite_oapi_sdk_rs::service::im::{
    HistoryWindow, ListMessageQuery, Message, MessageCardFormat, MessageContentError, MessageOrder,
};

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("test_app_id", "test_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

#[tokio::test]
async fn im_message_list_by_iterator_pages_and_limits() {
    let page1 = r#"{"code":0,"msg":"ok","data":{"items":[{"message_id":"m1"},{"message_id":"m2"}],"page_token":"next-1","has_more":true}}"#;
    let page2 = r#"{"code":0,"msg":"ok","data":{"items":[{"message_id":"m3"}],"page_token":"next-2","has_more":false}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, page1), http_response(200, page2)]).await;

    let client = client_for(addr);
    let chat_id = "chat".parse().unwrap();
    let option = common::tenant_option();
    let mut iter = client
        .im()
        .message
        .list_by_iterator(ListMessageQuery::chat(&chat_id).page_size(2), &option)
        .limit(2);

    let first = iter.next().await.unwrap().unwrap();
    let second = iter.next().await.unwrap().unwrap();
    let third = iter.next().await.unwrap();

    assert_eq!(first.message_id.valid().map(|id| id.as_str()), Some("m1"));
    assert_eq!(second.message_id.valid().map(|id| id.as_str()), Some("m2"));
    assert!(third.is_none());
    assert_eq!(iter.next_page_token(), Some("next-1"));
}

#[tokio::test]
async fn im_message_iterator_sends_page_token_on_resume() {
    let page1 = r#"{"code":0,"msg":"ok","data":{"items":[{"message_id":"m1"}],"page_token":"next-1","has_more":true}}"#;
    let page2 = r#"{"code":0,"msg":"ok","data":{"items":[{"message_id":"m2"}],"page_token":"next-2","has_more":false}}"#;
    let (addr, _h, requests) =
        mock_server_with_requests(vec![http_response(200, page1), http_response(200, page2)]).await;

    let client = client_for(addr);
    let chat_id = "chat".parse().unwrap();
    let query = ListMessageQuery::chat(&chat_id)
        .page_size(1)
        .page_token("seed-token");
    let option = common::tenant_option();
    let mut iter = client.im().message.list_by_iterator(query, &option);

    let _ = iter.next().await.unwrap();
    let _ = iter.next().await.unwrap();

    let reqs = requests.lock().unwrap();
    assert!(reqs[0].contains("GET /open-apis/im/v1/messages?"));
    assert!(reqs[0].contains("container_id=chat"));
    assert!(reqs[0].contains("container_id_type=chat"));
    assert!(reqs[0].contains("page_token=seed-token"));
    assert!(reqs[1].contains("page_token=next-1"));
}

#[tokio::test]
async fn im_message_iterator_next_page_token_uses_server_cursor_after_resume() {
    let page1 = r#"{"code":0,"msg":"ok","data":{"items":[{"message_id":"m1"}],"page_token":"next-1","has_more":true}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, page1)]).await;

    let client = client_for(addr);
    let chat_id = "chat".parse().unwrap();
    let query = ListMessageQuery::chat(&chat_id)
        .page_size(1)
        .page_token("seed-token");
    let option = common::tenant_option();
    let mut iter = client.im().message.list_by_iterator(query, &option);

    let _ = iter.next().await.unwrap();
    assert_eq!(iter.next_page_token(), Some("next-1"));
}

#[tokio::test]
async fn resumed_history_iterator_starts_without_buffered_items_or_an_old_limit() {
    let page = r#"{"code":0,"data":{"items":[{"message_id":"m1"},{"message_id":"m2"}],"page_token":"resume","has_more":true}}"#;
    let next = r#"{"code":0,"data":{"items":[{"message_id":"m3"}],"has_more":false}}"#;
    let (addr, _server, requests) =
        mock_server_with_requests(vec![http_response(200, page), http_response(200, next)]).await;
    let client = client_for(addr);
    let chat = "chat".parse().unwrap();
    let query = ListMessageQuery::chat(&chat).page_size(2);
    let option = common::tenant_option();
    let mut first = client
        .im()
        .message
        .list_by_iterator(query, &option)
        .limit(1);
    let message = first.next().await.unwrap().unwrap();
    assert_eq!(message.message_id.require().unwrap().as_str(), "m1");
    assert!(first.next().await.unwrap().is_none());

    let resume = query.page_token(first.next_page_token());
    let mut second = client.im().message.list_by_iterator(resume, &option);
    assert_eq!(second.next_page_token(), None);
    let message = second.next().await.unwrap().unwrap();
    assert_eq!(message.message_id.require().unwrap().as_str(), "m3");
    assert!(second.next().await.unwrap().is_none());

    let mut first = first.limit(2);
    let buffered = first.next().await.unwrap().unwrap();
    assert_eq!(buffered.message_id.require().unwrap().as_str(), "m2");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("page_token=resume"));
}

#[tokio::test]
async fn interleaved_history_iterators_keep_buffers_and_retries_with_their_identity() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0,"data":{"items":[{"message_id":"om_a"},{"message_id":"om_b"}],"has_more":true,"page_token":"a+/"}}"#),
        http_response(200, r#"{"code":0,"data":{"items":[{"message_id":"om_user"}],"has_more":false}}"#),
        http_response(200, r#"{"code":230073}"#),
        http_response(504, "{}"),
        http_response(200, r#"{"code":0,"data":{"items":[{"message_id":"om_c"}],"has_more":false}}"#),
    ]).await;
    let client = client_for(addr);
    let chat = "oc_chat".parse().unwrap();
    let query = ListMessageQuery::chat(&chat).page_size(2);
    let tenant = common::tenant_option();
    let user = RequestOption {
        user_access_token: Some("user-token".into()),
        ..Default::default()
    };
    let mut by_tenant = client.im().message.list_by_iterator(query, &tenant);
    let mut by_user = client.im().message.list_by_iterator(query, &user);

    let first = by_tenant.next().await.unwrap().unwrap();
    assert_eq!(first.message_id.require().unwrap().as_str(), "om_a");
    let other = by_user.next().await.unwrap().unwrap();
    assert_eq!(other.message_id.require().unwrap().as_str(), "om_user");
    let buffered = by_tenant.next().await.unwrap().unwrap();
    assert_eq!(buffered.message_id.require().unwrap().as_str(), "om_b");
    assert!(by_user.next().await.unwrap().is_none());
    assert_eq!(requests.lock().unwrap().len(), 2);

    let error = by_tenant.next().await.unwrap_err();
    assert_eq!(error.api_code(), Some(230073));
    assert_eq!(by_tenant.next_page_token(), Some("a+/"));
    let last = by_tenant.next().await.unwrap().unwrap();
    assert_eq!(last.message_id.require().unwrap().as_str(), "om_c");
    assert!(by_tenant.next().await.unwrap().is_none());

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    let target =
        "GET /open-apis/im/v1/messages?container_id=oc_chat&container_id_type=chat&page_size=2";
    check(&requests[0], target, "tenant-token", None);
    check(&requests[1], target, "user-token", None);
    let continuation = format!("{target}&page_token=a%2B%2F");
    for request in &requests[2..] {
        check(request, &continuation, "tenant-token", None);
    }
}

#[tokio::test]
async fn im_chat_members_iterator_requests_follow_up_page() {
    let page1 = r#"{"code":0,"msg":"ok","data":{"items":[{"member_id":"u1"}],"page_token":"token-1","has_more":true,"member_total":3}}"#;
    let page2 = r#"{"code":0,"msg":"ok","data":{"items":[{"member_id":"u2"}],"page_token":"token-2","has_more":false,"member_total":3}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, page1), http_response(200, page2)]).await;

    let client = client_for(addr);
    let mut iter =
        client
            .im()
            .chat_members
            .get_by_iterator(&"chat".parse().unwrap(), None, Some(1));
    let option = RequestOption {
        user_access_token: Some("user-token".to_string()),
        ..Default::default()
    };

    let first = Box::pin(iter.next(&option)).await.unwrap().unwrap();
    let second = Box::pin(iter.next(&option)).await.unwrap().unwrap();
    let third = Box::pin(iter.next(&option)).await.unwrap();

    assert_eq!(
        first.member_id.as_ref().and_then(|value| value.as_str()),
        Some("u1")
    );
    assert_eq!(
        second.member_id.as_ref().and_then(|value| value.as_str()),
        Some("u2")
    );
    assert!(third.is_none());
    assert_eq!(iter.next_page_token(), Some("token-2"));
}

#[tokio::test]
async fn im_message_iterator_preserves_token_on_empty_page() {
    let page1 = r#"{"code":0,"msg":"ok","data":{"items":[{"message_id":"m1"}],"page_token":"next-1","has_more":true}}"#;
    let page2 =
        r#"{"code":0,"msg":"ok","data":{"items":[],"page_token":"next-2","has_more":true}}"#;
    let (addr, _h) = mock_server(vec![http_response(200, page1), http_response(200, page2)]).await;

    let client = client_for(addr);
    let chat_id = "chat".parse().unwrap();
    let option = common::tenant_option();
    let mut iter = client
        .im()
        .message
        .list_by_iterator(ListMessageQuery::chat(&chat_id).page_size(1), &option);

    let first = iter.next().await.unwrap().unwrap();
    let second = iter.next().await.unwrap();

    assert_eq!(first.message_id.valid().map(|id| id.as_str()), Some("m1"));
    assert!(second.is_none());
    assert_eq!(iter.next_page_token(), Some("next-1"));
}

#[tokio::test]
async fn im_search_chat_iterator_errors_are_propagated() {
    let body = r#"{"code":20001,"msg":"bad request"}"#;
    let (addr, _h) = mock_server(vec![http_response(200, body)]).await;

    let client = client_for(addr);
    let mut iter = client
        .im()
        .chat
        .search_by_iterator(None, Some("hello"), Some(1));
    let option = RequestOption {
        user_access_token: Some("user-token".to_string()),
        ..Default::default()
    };

    let err = Box::pin(iter.next(&option)).await.unwrap_err();
    assert!(matches!(err, LarkError::Api(_)));
}

#[tokio::test]
async fn im_message_iterator_rejects_a_stalled_cursor_once_without_emitting_the_page() {
    let page = http_response(
        200,
        r#"{"code":0,"data":{"items":[{"message_id":"m1"}],"page_token":"private-cursor","has_more":true}}"#,
    );
    let (addr, _server, requests) =
        mock_server_with_requests(vec![page.clone(), page.clone(), page]).await;
    let client = client_for(addr);
    let chat_id = "chat".parse().unwrap();
    let option = common::tenant_option();
    let mut iter = client
        .im()
        .message
        .list_by_iterator(ListMessageQuery::chat(&chat_id).page_size(1), &option);

    let first = iter.next().await.unwrap().unwrap();
    assert_eq!(first.message_id.valid().map(|id| id.as_str()), Some("m1"));
    let error = iter.next().await.unwrap_err();
    assert!(matches!(error, LarkError::RepeatedPageToken));
    assert!(!error.to_string().contains("private-cursor"));
    assert!(iter.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("page_token=private-cursor"));
}

#[tokio::test]
async fn history_pages_change_only_the_opaque_cursor_including_after_an_empty_page() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0,"data":{"items":[],"has_more":true,"page_token":" +/a "}}"#),
        http_response(200, r#"{"code":0,"data":{"items":[{"message_id":"om_one","create_time":"1234"}],"has_more":true,"page_token":"b"}}"#),
        http_response(200, r#"{"code":0,"data":{"items":[{"message_id":"om_two","create_time":"1234"}],"has_more":false}}"#),
    ]).await;
    let client = client_for(addr);
    let chat = "oc_private".parse().unwrap();
    let window = HistoryWindow::around(1234, 0, 0).unwrap();
    let query = ListMessageQuery::chat(&chat)
        .window(window)
        .order(MessageOrder::Descending)
        .only_thread_root_messages(false)
        .with_sender_name(false)
        .card_format(MessageCardFormat::Original)
        .page_size(50)
        .page_token("seed");
    assert!(!format!("{query:?}").contains("seed"));
    let option = common::tenant_option();
    let mut pages = client.im().message.list_pages(query, &option);
    assert!(requests.lock().unwrap().is_empty());
    for (index, (cursor, id)) in [
        ("seed", None),
        (" +/a ", Some("om_one")),
        ("b", Some("om_two")),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(pages.next_page_token(), Some(cursor));
        let data = pages.next().await.unwrap().unwrap().into_data().unwrap();
        let items = data.items.unwrap();
        assert_eq!(
            items
                .first()
                .map(|m| m.message_id.require().unwrap().as_str()),
            id
        );
        for item in &items {
            assert!(window.contains(item.create_time_ms().unwrap().unwrap()));
        }
        assert_eq!(requests.lock().unwrap().len(), index + 1);
    }
    assert!(pages.next_page_token().is_none());
    assert!(pages.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for (request, token) in requests.iter().zip(["seed", "+%2B%2Fa+", "b"]) {
        let expected = format!(
            "GET /open-apis/im/v1/messages?card_msg_content_type=user_card_content&container_id=oc_private&container_id_type=chat&end_time=2&only_thread_root_messages=false&page_size=50&page_token={token}&sort_type=ByCreateTimeDesc&start_time=1&with_sender_name=false HTTP/1.1"
        );
        assert_eq!(request.lines().next(), Some(expected.as_str()));
        assert!(request.contains("authorization: Bearer tenant-token\r\n"));
    }
}

#[tokio::test]
async fn history_item_iterator_reuses_thread_options_and_stops_before_a_cycle() {
    let responses = ["next", "other", "private-seed"].map(|token| {
        http_response(200, &format!(r#"{{"code":0,"data":{{"items":[{{"message_id":"om_{token}"}}],"has_more":true,"page_token":"{token}"}}}}"#))
    });
    let (addr, _server, requests) = mock_server_with_requests(responses.into()).await;
    let client = client_for(addr);
    let thread = "omt_chat".parse().unwrap();
    let query = ListMessageQuery::thread(&thread)
        .with_sender_name(true)
        .card_format(MessageCardFormat::Raw)
        .order(MessageOrder::Ascending)
        .page_size(1)
        .page_token("private-seed");
    let option = common::tenant_option();
    let mut messages = client.im().message.list_by_iterator(query, &option);
    assert!(!format!("{messages:?}").contains("private-seed"));
    for id in ["om_next", "om_other"] {
        let message = messages.next().await.unwrap().unwrap();
        assert_eq!(message.message_id.require().unwrap().as_str(), id);
    }
    assert_eq!(
        messages.next().await.unwrap_err(),
        LarkError::RepeatedPageToken
    );
    assert!(messages.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for (request, token) in requests.iter().zip(["private-seed", "next", "other"]) {
        let expected = format!(
            "GET /open-apis/im/v1/messages?card_msg_content_type=raw_card_content&container_id=omt_chat&container_id_type=thread&page_size=1&page_token={token}&sort_type=ByCreateTimeAsc&with_sender_name=true HTTP/1.1"
        );
        assert_eq!(request.lines().next(), Some(expected.as_str()));
    }
}

#[tokio::test]
async fn failed_history_fetch_retains_the_cursor_and_missing_continuation_ends_it() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":230073,"msg":"private info"}"#),
        http_response(200, r#"{"code":0}"#),
        http_response(
            200,
            r#"{"code":0,"data":{"items":[],"has_more":true,"page_token":""}}"#,
        ),
    ])
    .await;
    let client = client_for(addr);
    let thread = "omt_chat".parse().unwrap();
    let query = ListMessageQuery::thread(&thread).page_token("original");
    let option = common::tenant_option();
    let mut pages = client.im().message.list_pages(query, &option);
    let error = pages.next().await.unwrap_err();
    assert_eq!(error.api_code(), Some(230073));
    assert!(!format!("{error:?} {error}").contains("private"));
    assert_eq!(pages.next_page_token(), Some("original"));
    let error = pages.next().await.unwrap_err();
    assert!(matches!(
        error,
        LarkError::MissingResponseField { field: "data", .. }
    ));
    assert_eq!(pages.next_page_token(), Some("original"));
    assert_eq!(pages.next().await.unwrap_err(), LarkError::MissingPageToken);
    assert!(pages.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in requests.iter() {
        check(
            request,
            "GET /open-apis/im/v1/messages?container_id=omt_chat&container_id_type=thread&page_token=original",
            "tenant-token",
            None,
        );
    }
}

#[tokio::test]
async fn history_rejects_invalid_filters_and_overflow_before_token_lookup() {
    let (addr, _server, requests) = mock_server_with_requests(vec![]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let thread = "omt_chat".parse().unwrap();
    let chat = "oc_chat".parse().unwrap();
    let option = RequestOption::default();
    for query in [
        ListMessageQuery::thread(&thread).start_time_seconds(1),
        ListMessageQuery::thread(&thread).end_time_seconds(2),
        ListMessageQuery::thread(&thread).only_thread_root_messages(false),
        ListMessageQuery::chat(&chat).start_time_seconds(-1),
        ListMessageQuery::chat(&chat)
            .start_time_seconds(2)
            .end_time_seconds(1),
        ListMessageQuery::chat(&chat).page_size(0),
        ListMessageQuery::chat(&chat).page_size(51),
        ListMessageQuery::chat(&chat).page_token(""),
    ] {
        assert!(matches!(
            client.im().message.list_by_query(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        let mut pages = client.im().message.list_pages(query, &option);
        assert!(matches!(
            pages.next().await,
            Err(LarkError::IllegalParam(_))
        ));
        let mut iterator = client.im().message.list_by_iterator(query, &option);
        assert!(matches!(
            iterator.next().await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    assert!(HistoryWindow::around(i64::MAX, 0, 1).is_err());
    assert!(HistoryWindow::from_milliseconds(20, 19).is_err());
    assert!(HistoryWindow::around(1, 2, 0).is_err());
    let window = HistoryWindow::from_milliseconds(999, 1000).unwrap();
    assert_eq!((window.start_seconds(), window.end_seconds()), (0, 2));
    assert!(window.contains(999) && window.contains(1000));
    assert!(!window.contains(998) && !window.contains(1001));
    let missing = Message::default();
    assert_eq!(missing.create_time_ms().unwrap(), None);
    for value in ["9223372036854775808", "-1", " 123", ""] {
        let message: Message =
            serde_json::from_value(serde_json::json!({"create_time":value})).unwrap();
        assert!(matches!(
            message.create_time_ms(),
            Err(LarkError::MessageContent(MessageContentError::Invalid(
                "create_time"
            )))
        ));
    }
}
