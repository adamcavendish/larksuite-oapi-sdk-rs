mod common;

use common::{http_response, mock_server, mock_server_with_requests};

use larksuite_oapi_sdk_rs::LarkClient;
use larksuite_oapi_sdk_rs::error::LarkError;
use larksuite_oapi_sdk_rs::req::RequestOption;
use larksuite_oapi_sdk_rs::service::im::ListMessageQuery;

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
    let mut iter = client
        .im()
        .message
        .list_by_iterator(ListMessageQuery::chat(&chat_id).page_size(2))
        .limit(2);
    let option = RequestOption {
        tenant_access_token: Some("tenant-token".to_string()),
        ..Default::default()
    };

    let first = Box::pin(iter.next(&option)).await.unwrap().unwrap();
    let second = Box::pin(iter.next(&option)).await.unwrap().unwrap();
    let third = Box::pin(iter.next(&option)).await.unwrap();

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
    let mut iter = client
        .im()
        .message
        .list_by_iterator(ListMessageQuery::chat(&chat_id).page_size(1))
        .page_token("seed-token");
    let option = RequestOption {
        tenant_access_token: Some("tenant-token".to_string()),
        ..Default::default()
    };

    let _ = Box::pin(iter.next(&option)).await.unwrap();
    let _ = Box::pin(iter.next(&option)).await.unwrap();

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
    let mut iter = client
        .im()
        .message
        .list_by_iterator(ListMessageQuery::chat(&chat_id).page_size(1))
        .page_token("seed-token");
    let option = RequestOption {
        tenant_access_token: Some("tenant-token".to_string()),
        ..Default::default()
    };

    let _ = Box::pin(iter.next(&option)).await.unwrap();
    assert_eq!(iter.next_page_token(), Some("next-1"));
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
    let mut iter = client
        .im()
        .message
        .list_by_iterator(ListMessageQuery::chat(&chat_id).page_size(1));
    let option = RequestOption {
        tenant_access_token: Some("tenant-token".to_string()),
        ..Default::default()
    };

    let first = Box::pin(iter.next(&option)).await.unwrap().unwrap();
    let second = Box::pin(iter.next(&option)).await.unwrap();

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
    let mut iter = client
        .im()
        .message
        .list_by_iterator(ListMessageQuery::chat(&chat_id).page_size(1));
    let option = RequestOption {
        tenant_access_token: Some("tenant-token".into()),
        ..Default::default()
    };

    let first = Box::pin(iter.next(&option)).await.unwrap().unwrap();
    assert_eq!(first.message_id.valid().map(|id| id.as_str()), Some("m1"));
    let error = Box::pin(iter.next(&option)).await.unwrap_err();
    assert!(matches!(error, LarkError::RepeatedPageToken));
    assert!(!error.to_string().contains("private-cursor"));
    assert!(Box::pin(iter.next(&option)).await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("page_token=private-cursor"));
}
