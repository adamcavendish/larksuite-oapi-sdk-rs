mod common;
#[path = "im_user_features/feed_groups.rs"]
mod feed_groups;

use std::net::SocketAddr;

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::im::{
    ChatUserSettingUpdate, CreateFeedGroup, FeedGroupListQuery, MessageFolderSource,
    UpdateFeedGroup,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};
use serde_json::{Value, json};

fn client_for(addr: SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_retries(3)
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("im-user".into()),
        ..Default::default()
    }
}

fn tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("im-tenant".into()),
        ..Default::default()
    }
}

fn success(data: Value) -> String {
    http_response(200, &json!({"code":0,"data":data}).to_string())
}

fn check(request: &str, target: &str, token: &str, expected: Option<Value>) {
    let (headers, body) = request.split_once("\r\n\r\n").unwrap();
    assert_eq!(
        headers.lines().next().unwrap(),
        format!("{target} HTTP/1.1")
    );
    assert!(
        headers
            .lines()
            .any(|line| line == format!("authorization: Bearer {token}"))
    );
    match expected {
        Some(value) => assert_eq!(serde_json::from_str::<Value>(body).unwrap(), value),
        None => assert_eq!(body, ""),
    }
}

#[tokio::test]
async fn bots_and_message_folders_support_both_credentials_and_recursive_entries() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"bot_id":"ou_bot","bot_name":"值班"}]})),
        success(json!({"items":[]})),
        success(json!({"all_count":"12","items":[{
            "file_key":"sub","name":"design","is_folder":true,"children_count":"1",
            "children":[{"file_key":"f","name":"a.png","is_folder":false,"mimetype":"image/png",
                         "parent_folder_key":"sub","size":"9007199254740993"}]
        }]})),
        success(json!({"items":[{"is_folder":true,"children_count":"4"}]})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let im = client.im();
    let bots = im
        .chat_members
        .bots("oc_ /?#%", &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .items
        .unwrap();
    assert_eq!(bots[0].bot_id.as_deref(), Some("ou_bot"));
    assert_eq!(bots[0].bot_name.as_deref(), Some("值班"));
    let bots = im
        .chat_members
        .bots("oc_a", &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(bots.items.unwrap().is_empty());

    let tree = im
        .file
        .folder(
            "dir/?",
            MessageFolderSource::MessageLink("a+/= #"),
            Some(true),
            &tenant(),
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(tree.all_count.as_deref(), Some("12"));
    let folders = tree.items.unwrap();
    assert_eq!(folders[0].children_count.as_deref(), Some("1"));
    let file = &folders[0].children.as_ref().unwrap()[0];
    assert_eq!(file.is_folder, Some(false));
    assert_eq!(file.file_key.as_deref(), Some("f"));
    assert_eq!(file.mimetype.as_deref(), Some("image/png"));
    assert_eq!(file.parent_folder_key.as_deref(), Some("sub"));
    assert_eq!(file.size.as_deref(), Some("9007199254740993"));
    let source = MessageFolderSource::Message("om_a");
    let shallow = im
        .file
        .folder("dir", source, Some(false), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(shallow.items.unwrap()[0].children.is_none());
    im.file.folder("dir", source, None, &user()).await.unwrap();

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    check(
        &requests[0],
        "GET /open-apis/im/v1/chats/oc_%20%2F%3F%23%25/members/bots",
        "im-user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/im/v1/chats/oc_a/members/bots",
        "im-tenant",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/im/v1/files/dir%2F%3F/folder?recursive=true&srcid=a%2B%2F%3D+%23&srctype=messagelink",
        "im-tenant",
        None,
    );
    check(
        &requests[3],
        "GET /open-apis/im/v1/files/dir/folder?recursive=false&srcid=om_a&srctype=message",
        "im-user",
        None,
    );
    check(
        &requests[4],
        "GET /open-apis/im/v1/files/dir/folder?srcid=om_a&srctype=message",
        "im-user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn bot_and_folder_reads_share_the_managed_tenant_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        success(json!({"items":[]})),
    ])
    .await;
    let client = client_for(addr);
    let im = client.im();
    let option = RequestOption::default();
    im.chat_members.bots("oc_a", &option).await.unwrap();
    im.file
        .folder("dir", MessageFolderSource::Message("om_a"), None, &option)
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    check(
        &requests[1],
        "GET /open-apis/im/v1/chats/oc_a/members/bots",
        "managed",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/im/v1/files/dir/folder?srcid=om_a&srctype=message",
        "managed",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn nickname_is_self_only_and_uses_delete_to_clear() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"nickname":""})),
        http_response(200, r#"{"code":0}"#),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let chat = client.im().chat;
    let nickname = "张".repeat(100);
    let result = chat.get_nickname("oc/a", &user()).await.unwrap();
    assert_eq!(result.data.unwrap().nickname.as_deref(), Some(""));
    assert!(
        chat.update_nickname("oc/a", &nickname, &user())
            .await
            .unwrap()
            .success()
    );
    assert!(
        chat.delete_nickname("oc/a", &user())
            .await
            .unwrap()
            .success()
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/im/v1/chats/oc%2Fa/nickname",
        "im-user",
        None,
    );
    check(
        &requests[1],
        "PUT /open-apis/im/v1/chats/oc%2Fa/nickname",
        "im-user",
        Some(json!({"nickname":nickname})),
    );
    check(
        &requests[2],
        "DELETE /open-apis/im/v1/chats/oc%2Fa/nickname",
        "im-user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn preferences_distinguish_false_from_omitted_and_report_partial_failures() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504,""),
        success(json!({
            "items":[{"chat_id":"b","is_muted":false},{"chat_id":"a","is_muted":true,"is_mute_at_all":false}],
            "invalid_ids":[{"id":"bad","msg":"invalid_format"}]
        })),
        success(json!({"invalid_ids":[{"id":"c","msg":"invalid_request"}]})),
    ]).await;
    let client = client_for(addr);
    let chat = client.im().chat;
    let data = chat
        .batch_query_user_settings(&["a", "bad", "b"], &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let items = data.items.unwrap();
    assert_eq!(items[0].chat_id.as_deref(), Some("b"));
    assert_eq!(items[0].is_muted, Some(false));
    assert_eq!(items[0].is_mute_at_all, None);
    assert_eq!(items[1].is_mute_at_all, Some(false));
    assert_eq!(data.invalid_ids.unwrap()[0].id.as_deref(), Some("bad"));

    let updates = [
        ChatUserSettingUpdate::new("a").is_muted(false),
        ChatUserSettingUpdate::new("b").is_mute_at_all(true),
        ChatUserSettingUpdate::new("a").is_muted(true),
        ChatUserSettingUpdate::new("c"),
    ];
    let resp = chat
        .batch_update_user_settings(&updates, &user())
        .await
        .unwrap();
    assert!(resp.success());
    let invalid = resp.data.unwrap().invalid_ids.unwrap();
    assert_eq!(invalid[0].id.as_deref(), Some("c"));
    assert_eq!(invalid[0].msg.as_deref(), Some("invalid_request"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for req in &requests[..2] {
        check(
            req,
            "POST /open-apis/im/v1/chat_user_setting/batch_query",
            "im-user",
            Some(json!({"chat_ids":["a","bad","b"]})),
        );
    }
    check(
        &requests[2],
        "POST /open-apis/im/v1/chat_user_setting/batch_update",
        "im-user",
        Some(json!({
            "chat_settings":[{"chat_id":"a","is_muted":false},{"chat_id":"b","is_mute_at_all":true},
                {"chat_id":"a","is_muted":true},{"chat_id":"c"}]
        })),
    );
    server.abort();
}

async fn write_errors(client: &LarkClient, option: &RequestOption) -> [LarkError; 8] {
    let im = client.im();
    let groups = im.feed_groups();
    let updates = [ChatUserSettingUpdate::new("oc").is_muted(true)];
    [
        im.chat
            .update_nickname("oc", "name", option)
            .await
            .unwrap_err(),
        im.chat.delete_nickname("oc", option).await.unwrap_err(),
        im.chat
            .batch_update_user_settings(&updates, option)
            .await
            .unwrap_err(),
        groups
            .create(&CreateFeedGroup::normal("test"), None, option)
            .await
            .unwrap_err(),
        groups
            .update("ofg", &UpdateFeedGroup::new().name("new"), None, option)
            .await
            .unwrap_err(),
        groups.delete("ofg", option).await.unwrap_err(),
        groups
            .batch_add_item("ofg", &["oc"], option)
            .await
            .unwrap_err(),
        groups
            .batch_remove_item("ofg", &["oc"], option)
            .await
            .unwrap_err(),
    ]
}

#[tokio::test]
async fn im_writes_never_replay_and_surface_platform_errors() {
    for (status, headers, body) in [
        (504, "", ""),
        (307, "Location: /unexpected-replay\r\n", ""),
        (
            200,
            "Content-Type: application/json\r\n",
            r#"{"code":9499,"msg":"denied","data":"unexpected"}"#,
        ),
    ] {
        let response = http_response_with_headers(status, headers, body);
        let (addr, server, requests) = mock_server_with_requests(vec![response]).await;
        for err in write_errors(&client_for(addr), &user()).await {
            if status == 504 {
                assert!(matches!(err, LarkError::ServerTimeout(_)));
            } else if status == 307 {
                assert!(
                    matches!(err, LarkError::Http(aioduct::Error::Status(code)) if code == 307)
                );
            } else {
                assert!(matches!(err, LarkError::Api(error) if error.code == 9499));
            }
        }
        assert_eq!(requests.lock().unwrap().len(), 8);
        server.abort();
    }
}

#[tokio::test]
async fn user_only_methods_reject_invalid_credentials_and_download_mode_locally() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let im = client.im();
    let groups = im.feed_groups();
    let query = FeedGroupListQuery::new();
    let mut headers = http::HeaderMap::new();
    headers.insert("Authorization", "Bearer other".parse().unwrap());
    for option in [
        RequestOption::default(),
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
        tenant(),
        RequestOption {
            app_access_token: Some("app".into()),
            ..Default::default()
        },
        RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..user()
        },
        RequestOption {
            headers: Some(headers),
            ..user()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
    ] {
        for err in write_errors(&client, &option).await.into_iter().chain([
            im.chat.get_nickname("oc", &option).await.unwrap_err(),
            im.chat
                .batch_query_user_settings(&["oc"], &option)
                .await
                .unwrap_err(),
            groups.list(&query, &option).await.unwrap_err(),
            groups.list_item("ofg", &query, &option).await.unwrap_err(),
            groups
                .batch_query(&["ofg"], None, &option)
                .await
                .unwrap_err(),
            groups
                .batch_query_item("ofg", &["oc"], &option)
                .await
                .unwrap_err(),
        ]) {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn invalid_paths_batches_and_patches_do_not_send_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    let im = client.im();
    let groups = im.feed_groups();
    let option = user();
    let source = MessageFolderSource::Message("om");
    let oversized = [ChatUserSettingUpdate::new("oc").is_muted(true); 11];
    let invalid_page = FeedGroupListQuery::new().page(PageQuery::new().page_size(51));
    for err in [
        im.chat_members.bots("..", &option).await.unwrap_err(),
        im.chat_members
            .bots("oc", &RequestOption::default())
            .await
            .unwrap_err(),
        im.file
            .folder(" ", source, None, &option)
            .await
            .unwrap_err(),
        im.file
            .folder(
                "dir",
                source,
                None,
                &RequestOption {
                    file_download: true,
                    ..tenant()
                },
            )
            .await
            .unwrap_err(),
        im.file
            .folder("dir", MessageFolderSource::MessageLink(""), None, &option)
            .await
            .unwrap_err(),
        im.chat.get_nickname(".", &option).await.unwrap_err(),
        im.chat
            .update_nickname("oc", "", &option)
            .await
            .unwrap_err(),
        im.chat
            .update_nickname("oc", &"张".repeat(101), &option)
            .await
            .unwrap_err(),
        im.chat
            .batch_query_user_settings(&["oc"; 11], &option)
            .await
            .unwrap_err(),
        im.chat
            .batch_update_user_settings(&oversized, &option)
            .await
            .unwrap_err(),
        im.chat
            .batch_query_user_settings(&[], &option)
            .await
            .unwrap_err(),
        groups
            .update("ofg", &UpdateFeedGroup::new(), None, &option)
            .await
            .unwrap_err(),
        groups.delete("..", &option).await.unwrap_err(),
        groups.batch_query(&[], None, &option).await.unwrap_err(),
        groups
            .batch_add_item("ofg", &[], &option)
            .await
            .unwrap_err(),
        groups.list(&invalid_page, &option).await.unwrap_err(),
        groups
            .list_item("ofg", &invalid_page, &option)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}
