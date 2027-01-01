mod common;

use std::sync::Mutex;

use larksuite_oapi_sdk_rs::req::RequestOption;
use larksuite_oapi_sdk_rs::service::bot::v3::{
    BotMenu, BotMenuBehavior, BotMenuBehaviors, BotMenuIcon, BotMenuItem, BotMenuRedirectLink,
    BotMenuUser, BotMenuUserIdType,
};
use larksuite_oapi_sdk_rs::service::bot::v4::{BotSearchFilter, SearchBotReqBody};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app_id", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

#[tokio::test]
async fn bot_v4_search_uses_user_token_and_pages() {
    let page_one = r#"{"code":0,"msg":"ok","data":{"items":[{"id":"bot-1","display_info":"First"}],"page_token":"next","has_more":true}}"#;
    let page_two = r#"{"code":0,"msg":"ok","data":{"items":[{"id":"bot-2"}],"has_more":false}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, page_one),
        http_response(200, page_two),
    ])
    .await;
    let client = client_for(addr);
    let mut filter = BotSearchFilter::default();
    filter.chat_ids = vec!["oc_1".into()];
    filter.has_chatter = Some(true);
    let body = SearchBotReqBody::new("calendar").filter(filter);
    let option = RequestOption {
        user_access_token: Some("user-token".into()),
        ..Default::default()
    };

    let bot_v4 = client.bot_v4();
    let mut iterator = bot_v4
        .bot
        .search_by_iterator(&body, Some(10), Some("open_id"))
        .limit(2);
    assert_eq!(
        iterator.next(&option).await.unwrap().unwrap().id.as_deref(),
        Some("bot-1")
    );
    assert_eq!(
        iterator.next(&option).await.unwrap().unwrap().id.as_deref(),
        Some("bot-2")
    );
    assert!(iterator.next(&option).await.unwrap().is_none());

    let requests = requests.lock().unwrap().join("\n");
    assert!(requests.contains("POST /open-apis/bot/v4/bot/search?"));
    assert!(requests.contains("user_id_type=open_id"));
    assert!(requests.contains("page_token=next"));
    assert!(requests.contains(r#""chat_ids":["oc_1"]"#));
}

fn tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant-token".into()),
        ..Default::default()
    }
}

fn basic_menu() -> BotMenu {
    BotMenu::new(vec![BotMenuItem::actions(
        "private-name",
        vec![BotMenuBehavior::event("private-key")],
    )])
}

#[tokio::test]
async fn bot_v3_menu_encodes_user_and_three_levels_and_keeps_unknown_actions() {
    let mut link = BotMenuRedirectLink::new("https://private.example");
    link.ios_url = Some("app://ios".into());
    link.android_url = Some("app://android".into());
    link.pc_url = Some("app://pc".into());
    link.web_url = Some("https://example.com".into());
    let mut open = BotMenuItem::actions(
        "Open",
        vec![
            BotMenuBehavior::target(link).primary(true),
            BotMenuBehavior::event("private-event").primary(false),
            BotMenuBehavior::send_message(),
        ],
    );
    open.i18n_name.insert("zh_cn".into(), "打开".into());
    open.icon = Some(BotMenuIcon::library("add_outlined", Some("blue".into())));
    open.tag = Some("private-tag".into());
    let mut leaf = BotMenuItem::leaf("private-item", BotMenuBehavior::event("private-key"));
    leaf.icon = Some(BotMenuIcon::image("private-image"));
    let parent = BotMenuItem::submenu(
        "More",
        vec![
            BotMenuItem::actions("Send", vec![BotMenuBehavior::send_message()]),
            BotMenuItem::submenu("Tools", vec![leaf]),
        ],
    );
    let menu = BotMenu::new(vec![open, parent]);
    let expected = json!({
        "bot_menu_items":[
            {"name":"Open","i18n_name":{"zh_cn":"打开"},"tag":"private-tag",
             "icon":{"ud_icon":{"token":"add_outlined","color":"blue"}},
             "behaviors":[
                {"type":"target","target":{"common_url":"https://private.example","ios_url":"app://ios",
                 "android_url":"app://android","pc_url":"app://pc","web_url":"https://example.com"},"is_primary":true},
                {"type":"event_key","event_key":"private-event","is_primary":false},
                {"type":"send_message"}
             ]},
            {"name":"More","children":[
                {"name":"Send","behaviors":[{"type":"send_message"}]},
                {"name":"Tools","children":[{"name":"private-item","icon":{"file_key":"private-image"},
                 "behaviors":{"type":"event_key","event_key":"private-key"}}]}
            ]}
        ]
    });
    let mut returned = expected.clone();
    returned["bot_menu_id"] = json!("private-menu-id");
    let (addr,server,requests) = mock_server_with_requests(vec![
        success(json!({"bot_menu":returned})),
        http_response(504,""),
        success(json!({"bot_menu":{"bot_menu_items":[{"name":"private","behaviors":[{"type":"future"}]}]}})),
        http_response(200,r#"{"code":0}"#),
        success(json!({})),
    ]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(2)
        .build()
        .unwrap();
    let resource = client.bot_v3().bot_menu;
    let option = tenant();
    let user = BotMenuUser::new("a+/%2F");
    let set = resource
        .set(user.id_type(BotMenuUserIdType::UnionId), &menu, &option)
        .await
        .unwrap();
    let get = resource
        .get(user.id_type(BotMenuUserIdType::UserId), &option)
        .await
        .unwrap();
    let deleted = resource
        .delete(user.id_type(BotMenuUserIdType::OpenId), &option)
        .await
        .unwrap();
    assert!(!format!("{menu:?} {set:?} {get:?} {deleted:?}").contains("private"));
    assert_eq!(json!(set.data.unwrap().bot_menu.unwrap()), returned);
    let fetched = get.data.unwrap().bot_menu.unwrap();
    let Some(BotMenuBehaviors::List(actions)) = &fetched.bot_menu_items[0].behaviors else {
        panic!("expected action list")
    };
    assert_eq!(actions[0].kind.as_deref(), Some("future"));
    assert!(deleted.success());
    assert!(
        resource
            .get(user, &option)
            .await
            .unwrap()
            .data
            .unwrap()
            .bot_menu
            .is_none()
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    check(
        &requests[0],
        "POST /open-apis/bot/v3/bot_menu?user_id_type=union_id",
        "tenant-token",
        Some(json!({"user_id":"a+/%2F","bot_menu":expected})),
    );
    for req in &requests[1..3] {
        check(
            req,
            "GET /open-apis/bot/v3/bot_menu?user_id=a%2B%2F%252F&user_id_type=user_id",
            "tenant-token",
            None,
        );
    }
    check(
        &requests[3],
        "DELETE /open-apis/bot/v3/bot_menu?user_id_type=open_id",
        "tenant-token",
        Some(json!({"user_id":"a+/%2F"})),
    );
    check(
        &requests[4],
        "GET /open-apis/bot/v3/bot_menu?user_id=a%2B%2F%252F",
        "tenant-token",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn bot_v3_rejects_invalid_trees_and_actions_before_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let resource = client.bot_v3().bot_menu;
    let valid = BotMenuItem::actions("Run", vec![BotMenuBehavior::send_message()]);
    let leaf = BotMenuItem::leaf("Run", BotMenuBehavior::send_message());
    let mut both = valid.clone();
    both.children = Some(vec![valid.clone()]);
    let mut tagged = valid.clone();
    tagged.tag = Some("x".repeat(21));
    let mut localized = valid.clone();
    localized.i18n_name.insert("en_us".into(), "x".into());
    let mut icon = valid.clone();
    icon.icon = Some(BotMenuIcon::image(" "));
    let mut mixed = BotMenuBehavior::event("run");
    mixed.target = Some(BotMenuRedirectLink::new("https://example.com"));
    let nested =
        |children| BotMenuItem::submenu("Outer", vec![BotMenuItem::submenu("Inner", children)]);
    for items in [
        vec![],
        vec![valid.clone(); 6],
        vec![BotMenuItem::submenu("Outer", vec![valid.clone(); 31])],
        vec![nested(vec![leaf.clone(); 4])],
        vec![nested(vec![BotMenuItem::submenu(
            "Extra",
            vec![leaf.clone()],
        )])],
        vec![BotMenuItem::submenu(
            "Outer",
            vec![BotMenuItem::submenu("Inner", vec![leaf.clone(); 3]); 25],
        )],
        vec![BotMenuItem::default()],
        vec![BotMenuItem::actions(
            " ",
            vec![BotMenuBehavior::send_message()],
        )],
        vec![BotMenuItem::actions("Run", vec![])],
        vec![BotMenuItem::submenu("Outer", vec![])],
        vec![both],
        vec![leaf],
        vec![nested(vec![valid])],
        vec![tagged],
        vec![localized],
        vec![icon],
        vec![BotMenuItem::actions("Run", vec![mixed])],
        vec![BotMenuItem::actions(
            "Run",
            vec![BotMenuBehavior::event(" ")],
        )],
        vec![BotMenuItem::actions(
            "Run",
            vec![BotMenuBehavior::event("x".repeat(21))],
        )],
        vec![BotMenuItem::actions(
            "Run",
            vec![BotMenuBehavior::target(BotMenuRedirectLink::default())],
        )],
        vec![BotMenuItem::actions(
            "Run",
            vec![BotMenuBehavior::target(BotMenuRedirectLink::new(
                "x".repeat(31),
            ))],
        )],
        vec![BotMenuItem::actions(
            "Run",
            vec![
                BotMenuBehavior::send_message(),
                BotMenuBehavior::event("key"),
            ],
        )],
        vec![BotMenuItem::actions(
            "Run",
            vec![
                BotMenuBehavior::send_message().primary(true),
                BotMenuBehavior::event("key").primary(true),
            ],
        )],
    ] {
        let err = resource
            .set(
                BotMenuUser::new("id"),
                &BotMenu::new(items),
                &RequestOption::default(),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

async fn menu_errors(
    client: &LarkClient,
    user: BotMenuUser<'_>,
    option: &RequestOption,
) -> [LarkError; 3] {
    let resource = client.bot_v3().bot_menu;
    [
        resource.get(user, option).await.unwrap_err(),
        resource.set(user, &basic_menu(), option).await.unwrap_err(),
        resource.delete(user, option).await.unwrap_err(),
    ]
}

#[tokio::test]
async fn bot_v3_requires_a_tenant_token_and_a_nonblank_user() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let mut headers = http::HeaderMap::new();
    headers.insert(http::header::AUTHORIZATION, "custom".parse().unwrap());
    let user = BotMenuUser::new("id");
    for option in [
        RequestOption::default(),
        RequestOption {
            user_access_token: Some("user".into()),
            ..tenant()
        },
        RequestOption {
            tenant_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            file_download: true,
            ..tenant()
        },
        RequestOption {
            headers: Some(headers.clone()),
            ..tenant()
        },
    ] {
        for err in menu_errors(&client, user, &option).await {
            assert!(matches!(err, LarkError::IllegalParam(_)));
        }
    }
    let managed = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    for err in menu_errors(&managed, BotMenuUser::new(" "), &RequestOption::default())
        .await
        .into_iter()
        .chain(menu_errors(&overridden, user, &tenant()).await)
    {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

fn raw_menu(method: http::Method) -> ApiReq {
    let mut req = ApiReq::new(method, "/gateway/open-apis/bot/v3/extra/%2e%2e/bot_menu/");
    req.supported_access_token_types = vec![AccessTokenType::Tenant];
    if req.http_method == http::Method::GET {
        req.query_params.set("user_id", "private-user");
    } else {
        req.body = Some(ReqBody::Json(json!({"user_id":"private-user"}).into()));
    }
    req
}

async fn write_errors(client: &LarkClient, option: &RequestOption) -> [LarkError; 4] {
    let menu = client.bot_v3().bot_menu;
    let user = BotMenuUser::new("private-user");
    [
        menu.set(user, &basic_menu(), option).await.unwrap_err(),
        menu.delete(user, option).await.unwrap_err(),
        client
            .raw_request_typed::<serde_json::Value>(&raw_menu(http::Method::POST), option)
            .await
            .unwrap_err(),
        client
            .raw_request_typed::<serde_json::Value>(&raw_menu(http::Method::DELETE), option)
            .await
            .unwrap_err(),
    ]
}

#[tokio::test]
async fn bot_v3_menu_writes_never_replay_after_redirect_timeout_or_managed_token_rejection() {
    let mut replies = vec![http_response_with_headers(307, "Location: /other\r\n", ""); 4];
    replies.extend(vec![http_response(504, ""); 4]);
    replies.push(http_response(
        200,
        r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
    ));
    replies.extend(vec![
        http_response(
            401,
            r#"{"code":99991663,"msg":"private-token-error"}"#
        );
        4
    ]);
    let (addr, server, requests) = mock_server_with_requests(replies).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(3)
        .build()
        .unwrap();
    for err in write_errors(&client, &tenant()).await {
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. })
        ));
    }
    for err in write_errors(&client, &tenant()).await {
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
        ));
    }
    for err in write_errors(&client, &RequestOption::default()).await {
        assert!(!format!("{err} {err:?}").contains("private-"));
        assert!(matches!(err,LarkError::Api(e) if e.code==99991663));
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 13);
    assert!(requests[8].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal"));
    for request in &requests[9..] {
        assert!(request.contains("authorization: Bearer managed"));
    }
    server.abort();
}

#[tokio::test]
async fn bot_v3_menu_diagnostics_redact_typed_and_raw_payloads_and_keep_request_ids() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let body = r#"{"code":9467,"msg":"private-echo","data":"private-data"}"#;
    let rejected = http_response_with_headers(
        403,
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        body,
    );
    let mut replies = vec![rejected; 7];
    replies.push(http_response(
        200,
        r#"{"code":0,"data":{"bot_menu":"private-invalid"}}"#,
    ));
    replies.push(http_response(200, r#"{"code":9001,"msg":"control"}"#));
    let (addr, server, requests) = mock_server_with_requests(replies).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = tenant();
    let user = BotMenuUser::new("private-user");
    let mut errors = Vec::from(menu_errors(&client, user, &option).await);
    for method in [http::Method::GET, http::Method::POST, http::Method::DELETE] {
        errors.push(
            client
                .raw_request_typed::<serde_json::Value>(&raw_menu(method), &option)
                .await
                .unwrap_err(),
        );
    }
    for err in errors {
        assert!(!format!("{err} {err:?}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected API rejection")
        };
        assert_eq!(e.code, 9467);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let raw = client
        .raw_request(&raw_menu(http::Method::DELETE), &option)
        .await
        .unwrap();
    assert_eq!(raw.status_code, 403);
    assert_eq!(raw.raw_body, body.as_bytes());
    let err = client
        .bot_v3()
        .bot_menu
        .get(user, &option)
        .await
        .unwrap_err();
    assert!(!format!("{err} {err:?}").contains("private-"));
    let req = ApiReq::new(http::Method::GET, "/open-apis/bot/v3/bot_menu/other");
    let err = client
        .raw_request_typed_with_token::<serde_json::Value>(req, AccessTokenType::Tenant, &option)
        .await
        .unwrap_err();
    assert!(matches!(err,LarkError::Api(e) if e.msg=="control"));
    assert_eq!(requests.lock().unwrap().len(), 9);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), 9);
    assert!(!logs.contains("private-"));
    server.abort();
}
