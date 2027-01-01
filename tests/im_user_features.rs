mod common;
#[path = "im_user_features/feed_groups.rs"]
mod feed_groups;

use std::net::SocketAddr;
use std::sync::Mutex;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::id::{ChatId, FileKey};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::im::v2::FeedShortcutPosition;
use larksuite_oapi_sdk_rs::service::im::{
    ChatMemberType, ChatUserSettingUpdate, CreateFeedGroup, FeedGroupListQuery, FlagTarget,
    ListChatMembersQuery, MessageFolderSource, UpdateFeedGroup,
};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, RequestOption};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

fn client_for(addr: SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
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

#[tokio::test]
async fn member_list_keeps_bot_only_pages_and_final_truncations() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "users": [], "bots": [{"member_id":"ou_bot","app_id":"cli_bot","name":"值班"}],
            "has_more":true, "page_token":"a+/= #", "truncations":[]
        })),
        success(json!({
            "users":[{"member_id":"ou_user","name":"Lin","tenant_key":"tenant"}],
            "user_total":324, "bot_total":1, "has_more":false, "page_token":"end",
            "truncations":[{"member_type":"user","limit":100},{"member_type":"future"}]
        })),
    ])
    .await;
    let client = client_for(addr);
    let members = client.im().chat_members;
    let chat_id = "oc_群/%".parse().unwrap();
    let query = ListChatMembersQuery::new(&chat_id);
    let first = members.list(&query, &user()).await.unwrap().data.unwrap();
    assert!(first.users.as_ref().unwrap().is_empty());
    let bot = &first.bots.as_ref().unwrap()[0];
    assert_eq!(bot.member_id.as_deref(), Some("ou_bot"));
    assert_eq!(bot.app_id.valid().map(|id| id.as_str()), Some("cli_bot"));
    assert_eq!(bot.name.as_deref(), Some("值班"));
    assert_eq!(first.next_page_token(), Some("a+/= #"));
    assert_eq!(requests.lock().unwrap().len(), 1);

    let next = query.page(PageQuery::new().page_token(first.next_page_token()));
    let last = members.list(&next, &user()).await.unwrap().data.unwrap();
    assert_eq!(last.next_page_token(), None);
    assert_eq!(last.page_token.as_deref(), Some("end"));
    assert_eq!(last.has_more, Some(false));
    assert_eq!((last.user_total, last.bot_total), (Some(324), Some(1)));
    assert!(last.bots.is_none());
    let users = last.users.unwrap();
    assert_eq!(
        users[0].member_id.as_ref().and_then(|value| value.as_str()),
        Some("ou_user")
    );
    assert_eq!(users[0].tenant_key.as_deref(), Some("tenant"));
    let caps = last.truncations.unwrap();
    assert_eq!(caps[0].member_type.as_deref(), Some("user"));
    assert_eq!(caps[0].limit, Some(100));
    assert_eq!(caps[1].member_type.as_deref(), Some("future"));

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let target = "GET /open-apis/im/v1/chats/oc_%E7%BE%A4%2F%25/members/list?member_id_type=open_id&page_size=20";
    check(&requests[0], target, "im-user", None);
    check(
        &requests[1],
        &format!("{target}&page_token=a%2B%2F%3D+%23"),
        "im-user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn member_list_encodes_filters_and_supports_tenant_tokens() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"users":[],"bots":[],"has_more":false})),
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        success(json!({"bots":[],"has_more":true,"page_token":""})),
    ])
    .await;
    let client = client_for(addr);
    let members = client.im().chat_members;
    let chat_id = "oc_chat".parse().unwrap();
    let query = ListChatMembersQuery::new(&chat_id)
        .member_id_type("union_id")
        .member_types([
            ChatMemberType::User,
            ChatMemberType::Bot,
            ChatMemberType::User,
        ])
        .page(PageQuery::new().page_size(100).page_token(""));
    let data = members.list(&query, &tenant()).await.unwrap().data.unwrap();
    assert!(data.users.unwrap().is_empty());
    assert!(data.bots.unwrap().is_empty());
    assert!(data.truncations.is_none());

    let bots = query
        .member_types([ChatMemberType::Bot])
        .member_id_type("user_id")
        .page(PageQuery::new().page_size(1));
    let data = members
        .list(&bots, &RequestOption::default())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.next_page_token(), None);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/im/v1/chats/oc_chat/members/list?member_id_type=union_id&member_types=user%2Cbot&page_size=100",
        "im-tenant",
        None,
    );
    assert!(requests[1].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    check(
        &requests[2],
        "GET /open-apis/im/v1/chats/oc_chat/members/list?member_id_type=user_id&member_types=bot&page_size=1",
        "managed",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn member_list_rejects_invalid_requests_before_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let members = client.im().chat_members;
    let chat_id = "oc_chat".parse().unwrap();
    let query = ListChatMembersQuery::new(&chat_id);
    for invalid in [
        query.member_id_type("app_id"),
        query.page(PageQuery::new().page_size(0)),
        query.page(PageQuery::new().page_size(101)),
    ] {
        assert!(matches!(
            members.list(&invalid, &RequestOption::default()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert("Authorization", "Bearer other".parse().unwrap());
    for option in [
        RequestOption {
            headers: Some(headers.clone()),
            ..user()
        },
        RequestOption {
            file_download: true,
            ..tenant()
        },
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            members.list(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    assert!(matches!(
        overridden.im().chat_members.list(&query, &user()).await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn member_list_redacts_typed_and_raw_diagnostics_and_keeps_error_ids() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"users":[{"name":"private-name"}]})),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":9499,"msg":"private-echo","data":"unexpected"}"#,
        ),
        http_response(403, "private-denied"),
        success(json!({"bots":"private-invalid"})),
        success(json!({"bots":[{"app_id":"private-app"}]})),
        success(json!({"bots":[{"app_id":"private-app"}]})),
        success(json!({"items":[]})),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let members = client.im().chat_members;
    let chat_id = "oc_private-chat".parse().unwrap();
    let query =
        ListChatMembersQuery::new(&chat_id).page(PageQuery::new().page_token("private-token"));
    let page = members.list(&query, &user()).await.unwrap().data.unwrap();
    assert_eq!(page.users.unwrap()[0].name.as_deref(), Some("private-name"));
    let rejected = members.list(&query, &user()).await.unwrap_err();
    assert!(!format!("{rejected:?} {rejected}").contains("private-"));
    let LarkError::Api(error) = rejected else {
        panic!("expected a platform error")
    };
    assert_eq!(error.code, 9499);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    for _ in 0..2 {
        let error = members.list(&query, &tenant()).await.unwrap_err();
        assert!(matches!(error, LarkError::Transport(_)));
        assert!(!format!("{error:?} {error}").contains("private-"));
    }
    for path in [
        "/gateway/open-apis/im/v1/chats/oc_private-raw/./members/list",
        "/gateway/open-apis/im/v1/chats/oc_private-raw/extra/%2e%2e/members/list/",
    ] {
        let raw = ApiReq::new(http::Method::GET, path);
        let response = client
            .raw_request_with_token(raw, AccessTokenType::User, &user())
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&response.raw_body).contains("private-app"));
    }
    members
        .bots(&"oc_neighbor".parse().unwrap(), &user())
        .await
        .unwrap();
    assert_eq!(requests.lock().unwrap().len(), 7);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=GET").count(), 7);
    assert!(logs.contains("/open-apis/im/v1/chats/:chat_id/members/list"));
    assert!(logs.contains("/oc_neighbor/members/bots"));
    assert!(!logs.contains("private-"));
    server.abort();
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
        .bots(&"oc_ /?#%".parse().unwrap(), &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .items
        .unwrap();
    assert_eq!(bots[0].bot_id.valid().map(|id| id.as_str()), Some("ou_bot"));
    assert_eq!(bots[0].bot_name.as_deref(), Some("值班"));
    let bots = im
        .chat_members
        .bots(&"oc_a".parse().unwrap(), &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(bots.items.unwrap().is_empty());

    let tree = im
        .file
        .folder(
            &"dir/?".parse().unwrap(),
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
    assert_eq!(file.file_key.valid().map(|id| id.as_str()), Some("f"));
    assert_eq!(file.mimetype.as_deref(), Some("image/png"));
    assert_eq!(
        file.parent_folder_key.valid().map(|id| id.as_str()),
        Some("sub")
    );
    assert_eq!(file.size.as_deref(), Some("9007199254740993"));
    let id = "om_a".parse().unwrap();
    let source = MessageFolderSource::Message(&id);
    let shallow = im
        .file
        .folder(&"dir".parse().unwrap(), source, Some(false), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(shallow.items.unwrap()[0].children.is_none());
    im.file
        .folder(&"dir".parse().unwrap(), source, None, &user())
        .await
        .unwrap();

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
    im.chat_members
        .bots(&"oc_a".parse().unwrap(), &option)
        .await
        .unwrap();
    im.file
        .folder(
            &"dir".parse().unwrap(),
            MessageFolderSource::Message(&"om_a".parse().unwrap()),
            None,
            &option,
        )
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
    let result = chat
        .get_nickname(&"oc/a".parse().unwrap(), &user())
        .await
        .unwrap();
    assert_eq!(result.data.unwrap().nickname.as_deref(), Some(""));
    assert!(
        chat.update_nickname(&"oc/a".parse().unwrap(), &nickname, &user())
            .await
            .unwrap()
            .success()
    );
    assert!(
        chat.delete_nickname(&"oc/a".parse().unwrap(), &user())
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
        .batch_query_user_settings(&["a", "bad", "b"].map(|id| id.parse().unwrap()), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let items = data.items.unwrap();
    assert_eq!(items[0].chat_id.valid().map(|id| id.as_str()), Some("b"));
    assert_eq!(items[0].is_muted, Some(false));
    assert_eq!(items[0].is_mute_at_all, None);
    assert_eq!(items[1].is_mute_at_all, Some(false));
    assert_eq!(data.invalid_ids.unwrap()[0].id.as_deref(), Some("bad"));

    let [a, b, c] = ["a", "b", "c"].map(|id| id.parse().unwrap());
    let updates = [
        ChatUserSettingUpdate::new(&a).is_muted(false),
        ChatUserSettingUpdate::new(&b).is_mute_at_all(true),
        ChatUserSettingUpdate::new(&a).is_muted(true),
        ChatUserSettingUpdate::new(&c),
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

async fn write_errors(client: &LarkClient, option: &RequestOption) -> [LarkError; 12] {
    let im = client.im();
    let groups = im.feed_groups();
    let chat_id = "oc".parse().unwrap();
    let updates = [ChatUserSettingUpdate::new(&chat_id).is_muted(true)];
    let flags = im.flags();
    let shortcuts = client.im_v2().feed_shortcuts();
    [
        flags
            .create(FlagTarget::Message(&"om_a".parse().unwrap()), option)
            .await
            .unwrap_err(),
        flags
            .cancel(FlagTarget::TopicThread(&"om_a".parse().unwrap()), option)
            .await
            .unwrap_err(),
        shortcuts
            .create(
                &["oc_a"].map(|id| id.parse().unwrap()),
                FeedShortcutPosition::Head,
                option,
            )
            .await
            .unwrap_err(),
        shortcuts
            .remove(&["oc_a"].map(|id| id.parse().unwrap()), option)
            .await
            .unwrap_err(),
        im.chat
            .update_nickname(&"oc".parse().unwrap(), "name", option)
            .await
            .unwrap_err(),
        im.chat
            .delete_nickname(&"oc".parse().unwrap(), option)
            .await
            .unwrap_err(),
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
            .batch_add_item("ofg", &["oc"].map(|id| id.parse().unwrap()), option)
            .await
            .unwrap_err(),
        groups
            .batch_remove_item("ofg", &["oc"].map(|id| id.parse().unwrap()), option)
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
                assert!(matches!(
                    err,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                ));
            } else if status == 307 {
                assert!(matches!(
                    err,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 307,
                        ..
                    })
                ));
            } else {
                assert!(matches!(err, LarkError::Api(error) if error.code == 9499));
            }
        }
        assert_eq!(requests.lock().unwrap().len(), 12);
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
            im.flags()
                .list(PageQuery::new(), &option)
                .await
                .unwrap_err(),
            client
                .im_v2()
                .feed_shortcuts()
                .list(None, &option)
                .await
                .unwrap_err(),
            im.chat
                .get_nickname(&"oc".parse().unwrap(), &option)
                .await
                .unwrap_err(),
            im.chat
                .batch_query_user_settings(&["oc"].map(|id| id.parse().unwrap()), &option)
                .await
                .unwrap_err(),
            groups.list(&query, &option).await.unwrap_err(),
            groups.list_item("ofg", &query, &option).await.unwrap_err(),
            groups
                .batch_query(&["ofg"], None, &option)
                .await
                .unwrap_err(),
            groups
                .batch_query_item("ofg", &["oc"].map(|id| id.parse().unwrap()), &option)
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
    let id = "om".parse().unwrap();
    let source = MessageFolderSource::Message(&id);
    let chat_id = "oc".parse().unwrap();
    let oversized = [ChatUserSettingUpdate::new(&chat_id).is_muted(true); 11];
    let invalid_page = FeedGroupListQuery::new().page(PageQuery::new().page_size(51));
    for err in [
        "..".parse::<ChatId>().unwrap_err(),
        im.chat_members
            .bots(&"oc".parse().unwrap(), &RequestOption::default())
            .await
            .unwrap_err(),
        " ".parse::<FileKey>().unwrap_err(),
        im.file
            .folder(
                &"dir".parse().unwrap(),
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
            .folder(
                &"dir".parse().unwrap(),
                MessageFolderSource::MessageLink(""),
                None,
                &option,
            )
            .await
            .unwrap_err(),
        ".".parse::<ChatId>().unwrap_err(),
        im.chat
            .update_nickname(&"oc".parse().unwrap(), "", &option)
            .await
            .unwrap_err(),
        im.chat
            .update_nickname(&"oc".parse().unwrap(), &"张".repeat(101), &option)
            .await
            .unwrap_err(),
        im.chat
            .batch_query_user_settings(&["oc"; 11].map(|id| id.parse().unwrap()), &option)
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

#[tokio::test]
async fn flags_keep_cancellations_and_messages_without_extra_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "flag_items": [],
            "delete_flag_items": [{"item_id":"om_gone","item_type":"0","flag_type":"2",
                "create_time":"100","update_time":"200"}],
            "has_more":true,"page_token":"token+/= #"
        })),
        success(json!({
            "flag_items":[{"item_id":"om_a","item_type":"11","flag_type":"1"},
                          {"item_id":"om_b","item_type":"99","flag_type":"42"}],
            "messages":[{"message_id":"om_a","content":"hello","body":{"content":"nested"}}],
            "has_more":false,"page_token":"end"
        })),
    ])
    .await;
    let client = client_for(addr);
    let flags = client.im().flags();
    let first = flags
        .list(PageQuery::new(), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(first.flag_items.as_ref().unwrap().is_empty());
    let deleted = &first.delete_flag_items.as_ref().unwrap()[0];
    assert_eq!(deleted.item_id.as_deref(), Some("om_gone"));
    assert_eq!(deleted.update_time.as_deref(), Some("200"));
    assert_eq!(first.next_page_token(), Some("token+/= #"));
    let query = PageQuery::new()
        .page_size(1)
        .page_token(first.next_page_token());
    let last = flags.list(query, &user()).await.unwrap().data.unwrap();
    assert_eq!(last.next_page_token(), None);
    assert_eq!(last.page_token.as_deref(), Some("end"));
    let items = last.flag_items.unwrap();
    assert_eq!(items[0].item_type.as_deref(), Some("11"));
    assert_eq!(items[1].flag_type.as_deref(), Some("42"));
    let messages = last.messages.unwrap();
    assert_eq!(
        messages[0].message_id.valid().map(|id| id.as_str()),
        Some("om_a")
    );
    assert_eq!(
        messages[0].content.as_ref().unwrap().as_str(),
        Some("hello")
    );
    assert_eq!(messages[0].fields["body"]["content"], "nested");

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "GET /open-apis/im/v1/flags?page_size=50&page_token=",
        "im-user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/im/v1/flags?page_size=1&page_token=token%2B%2F%3D+%23",
        "im-user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn flag_writes_target_exactly_one_layer_using_string_codes() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let flags = client.im().flags();
    for (index, (target, item_type, flag_type)) in [
        (FlagTarget::Message(&"om_a".parse().unwrap()), "0", "2"),
        (FlagTarget::TopicThread(&"om_a".parse().unwrap()), "4", "1"),
        (
            FlagTarget::MessageThread(&"om_a".parse().unwrap()),
            "11",
            "1",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        flags.create(target, &user()).await.unwrap();
        flags.cancel(target, &user()).await.unwrap();
        let body =
            json!({"flag_items":[{"item_id":"om_a","item_type":item_type,"flag_type":flag_type}]});
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), (index + 1) * 2);
        check(
            &requests[index * 2],
            "POST /open-apis/im/v1/flags",
            "im-user",
            Some(body.clone()),
        );
        check(
            &requests[index * 2 + 1],
            "POST /open-apis/im/v1/flags/cancel",
            "im-user",
            Some(body),
        );
    }
    server.abort();
}

#[tokio::test]
async fn shortcuts_omit_the_first_cursor_and_surface_stale_versions() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(
            json!({"shortcuts":[{"feed_card_id":"oc_a","type":1},{"type":99}],
            "has_more":true,"page_token":"v+/="}),
        ),
        http_response(200, r#"{"code":9499,"msg":"stale cursor"}"#),
        success(json!({"shortcuts":[],"has_more":false,"page_token":"end"})),
    ])
    .await;
    let client = client_for(addr);
    let shortcuts = client.im_v2().feed_shortcuts();
    let first = shortcuts.list(None, &user()).await.unwrap().data.unwrap();
    let items = first.shortcuts.as_ref().unwrap();
    assert_eq!(items[0].feed_card_id.as_deref(), Some("oc_a"));
    assert_eq!(items[1].type_, Some(99));
    let error = shortcuts
        .list(first.next_page_token(), &user())
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(e) if e.code == 9499));
    assert_eq!(requests.lock().unwrap().len(), 2);
    let fresh = shortcuts
        .list(Some(""), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(fresh.next_page_token(), None);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/im/v2/feed_shortcuts",
        "im-user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/im/v2/feed_shortcuts?page_token=v%2B%2F%3D",
        "im-user",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/im/v2/feed_shortcuts",
        "im-user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn shortcut_writes_preserve_order_explicit_tail_and_item_failures() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(
            json!({"failed_shortcuts":[{"shortcut":{"feed_card_id":"oc_a","type":1},"reason":2}]}),
        ),
        success(json!(null)),
        success(json!({"failed_shortcuts":[{"shortcut":{"feed_card_id":"oc_b"},"reason":77}]})),
    ])
    .await;
    let client = client_for(addr);
    let shortcuts = client.im_v2().feed_shortcuts();
    let ids = ["oc_b", "oc_a", "oc_b"].map(|id| id.parse().unwrap());
    let added = shortcuts
        .create(&ids, FeedShortcutPosition::Tail, &user())
        .await
        .unwrap();
    assert!(added.success());
    let failed = added.data.unwrap().failed_shortcuts.unwrap();
    assert_eq!(failed[0].reason, Some(2));
    assert_eq!(
        failed[0].shortcut.as_ref().unwrap().feed_card_id.as_deref(),
        Some("oc_a")
    );
    let head = shortcuts
        .create(
            &["oc_a"].map(|id| id.parse().unwrap()),
            FeedShortcutPosition::Head,
            &user(),
        )
        .await
        .unwrap();
    assert!(head.data.is_none());
    let removed = shortcuts.remove(&ids, &user()).await.unwrap();
    let failed = removed.data.unwrap().failed_shortcuts.unwrap();
    assert_eq!(failed[0].reason, Some(77));
    assert!(failed[0].shortcut.as_ref().unwrap().type_.is_none());

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let items = json!([{"feed_card_id":"oc_b","type":1},{"feed_card_id":"oc_a","type":1}]);
    check(
        &requests[0],
        "POST /open-apis/im/v2/feed_shortcuts",
        "im-user",
        Some(json!({"shortcuts":items,"is_header":false})),
    );
    check(
        &requests[1],
        "POST /open-apis/im/v2/feed_shortcuts",
        "im-user",
        Some(json!({"shortcuts":[{"feed_card_id":"oc_a","type":1}],"is_header":true})),
    );
    check(
        &requests[2],
        "POST /open-apis/im/v2/feed_shortcuts/remove",
        "im-user",
        Some(json!({"shortcuts":items})),
    );
    server.abort();
}

#[tokio::test]
async fn personal_feed_validation_rejects_bad_ids_limits_and_default_authorization() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let flags = client.im().flags();
    let shortcuts = client.im_v2().feed_shortcuts();
    let option = user();
    let ids = [
        "oc_0", "oc_1", "oc_2", "oc_3", "oc_4", "oc_5", "oc_6", "oc_7", "oc_8", "oc_9", "oc_10",
    ]
    .map(|id| id.parse().unwrap());
    for error in [
        flags
            .list(PageQuery::new().page_size(0), &option)
            .await
            .unwrap_err(),
        flags
            .list(PageQuery::new().page_size(51), &option)
            .await
            .unwrap_err(),
        flags
            .create(
                FlagTarget::TopicThread(&"omt_private".parse().unwrap()),
                &option,
            )
            .await
            .unwrap_err(),
        flags
            .cancel(FlagTarget::Message(&"om_".parse().unwrap()), &option)
            .await
            .unwrap_err(),
        shortcuts.remove(&[], &option).await.unwrap_err(),
        shortcuts
            .create(
                &["oc_a", "private-id"].map(|id| id.parse().unwrap()),
                FeedShortcutPosition::Head,
                &option,
            )
            .await
            .unwrap_err(),
        shortcuts.remove(&ids, &option).await.unwrap_err(),
    ] {
        assert!(matches!(error, LarkError::IllegalParam(_)));
        assert!(!error.to_string().contains("private"));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert("Authorization", "Bearer other".parse().unwrap());
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    assert!(matches!(
        overridden
            .im()
            .flags()
            .list(PageQuery::new(), &option)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(matches!(
        overridden
            .im_v2()
            .feed_shortcuts()
            .remove(&["oc_a"].map(|id| id.parse().unwrap()), &option)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    shortcuts.remove(&ids[..10], &option).await.unwrap();
    assert_eq!(requests.lock().unwrap().len(), 1);
    server.abort();
}

#[tokio::test]
async fn personal_feed_diagnostics_hide_message_content_and_shortcut_ids() {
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
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        r#"{"code":99991663,"msg":"private-echo","data":"bad"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"messages":[{"content":"private-message"}]})),
        success(json!({"shortcuts":[{"feed_card_id":"oc_private-chat"}]})),
        rejected.clone(),
        rejected.clone(),
        rejected.clone(),
        rejected,
        success(json!({"flag_items":[{"item_id":"om_private-raw"}]})),
        success(json!({"failed_shortcuts":[{"shortcut":{"feed_card_id":"oc_private-raw"}}]})),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let flags = client.im().flags();
    let shortcuts = client.im_v2().feed_shortcuts();
    let option = user();
    flags
        .list(PageQuery::new().page_token("private-cursor"), &option)
        .await
        .unwrap();
    shortcuts
        .list(Some("private-cursor"), &option)
        .await
        .unwrap();
    let message = "om_private-id".parse().unwrap();
    let target = FlagTarget::Message(&message);
    let ids = ["oc_private-id"].map(|id| id.parse().unwrap());
    for error in [
        flags.create(target, &option).await.unwrap_err(),
        flags.cancel(target, &option).await.unwrap_err(),
        shortcuts
            .create(&ids, FeedShortcutPosition::Head, &option)
            .await
            .unwrap_err(),
        shortcuts.remove(&ids, &option).await.unwrap_err(),
    ] {
        assert!(!format!("{error:?} {error}").contains("private-"));
        let LarkError::Api(error) = error else {
            panic!("expected a token rejection")
        };
        assert_eq!(error.code, 99991663);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    for (method, path) in [
        (http::Method::GET, "/gateway/open-apis/im/v1/./flags"),
        (
            http::Method::POST,
            "/gateway/open-apis/im/v2/feed_shortcuts/extra/%2e%2e/remove/",
        ),
    ] {
        let response = client
            .raw_request_with_token(ApiReq::new(method, path), AccessTokenType::User, &option)
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&response.raw_body).contains("private-raw"));
    }
    assert_eq!(requests.lock().unwrap().len(), 8);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), 8);
    assert!(logs.contains("/open-apis/im/v1/flags/cancel"));
    assert!(logs.contains("/open-apis/im/v2/feed_shortcuts/remove"));
    assert!(!logs.contains("private-"));
    server.abort();
}
