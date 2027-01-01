mod common;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use http::Method;
use larksuite_oapi_sdk_rs::service::base::v3::{
    CreateViewReqBody, SetViewCardReqBody, SetViewFilterReqBody, SetViewGroupReqBody,
    SetViewSortReqBody, SetViewTimebarReqBody, SetViewVisibleFieldsReqBody, ViewFilterCondition,
    ViewFilterLogic, ViewOrderRule, ViewType,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::{Value, json};

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("cli_example", "secret")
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

fn tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    }
}

fn check_write(request: &str, target: &str, token: &str, expected: Option<Value>) {
    check(request, target, token, expected);
    let ids: Vec<_> = request
        .lines()
        .filter_map(|line| line.strip_prefix("x-app-id: "))
        .collect();
    assert_eq!(ids, ["cli_example"]);
}

#[tokio::test]
async fn view_lifecycle_sends_one_request_per_call_and_preserves_names() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"id":"v1","name":"Main","type":"grid"})),
        success(json!({"view_id":"v2","view_name":" Week ","type":"calendar","color":4})),
        success(json!({"id":"v2","name":"Q1/2","type":"calendar"})),
        success(json!({})),
    ])
    .await;
    let sdk = client(addr);
    let views = sdk.base_v3().view;
    let mut headers = http::HeaderMap::new();
    headers.insert("x-app-id", "caller".parse().unwrap());
    headers.insert("x-trace", "keep".parse().unwrap());
    let option = RequestOption {
        headers: Some(headers),
        ..user()
    };
    let grid = views
        .create("b", "t", &CreateViewReqBody::new("Main"), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(grid.view_type.as_deref(), Some("grid"));
    assert_eq!(option.headers.unwrap()["x-app-id"], "caller");

    let body = CreateViewReqBody::new(" Week ").view_type(ViewType::Calendar);
    let calendar = views
        .create("b/?", "Sales /#", &body, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(calendar.id.as_deref(), Some("v2"));
    assert_eq!(calendar.name.as_deref(), Some(" Week "));
    assert_eq!(calendar.extra["color"].as_u64(), Some(4));
    let renamed = views
        .rename("b", "t", " Week ", "Q1/2", &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(renamed.name.as_deref(), Some("Q1/2"));
    assert!(
        views
            .delete("b", "t", "Q1/2", &tenant())
            .await
            .unwrap()
            .success()
    );

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[0].contains("x-trace: keep\r\n"));
    check_write(
        &requests[0],
        "POST /open-apis/base/v3/bases/b/tables/t/views",
        "user",
        Some(json!({"name":"Main"})),
    );
    check_write(
        &requests[1],
        "POST /open-apis/base/v3/bases/b%2F%3F/tables/Sales%20%2F%23/views",
        "tenant",
        Some(json!({"name":" Week ","type":"calendar"})),
    );
    check_write(
        &requests[2],
        "PATCH /open-apis/base/v3/bases/b/tables/t/views/%20Week%20",
        "user",
        Some(json!({"name":"Q1/2"})),
    );
    check_write(
        &requests[3],
        "DELETE /open-apis/base/v3/bases/b/tables/t/views/Q1%2F2",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn filter_conditions_keep_tuple_arity_json_operands_and_response_shapes() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "logic":"or", "conditions":[{"field_name":"Owner"},["Count",">",0]], "future":true
        })),
        success(json!({"conditions":[]})),
    ])
    .await;
    let sdk = client(addr);
    let views = sdk.base_v3().view;
    let filter = SetViewFilterReqBody::new([
        ViewFilterCondition::empty("Owner"),
        ViewFilterCondition::non_empty("Due"),
        ViewFilterCondition::new("Done", "==", json!(false).into()),
        ViewFilterCondition::new("Count", ">", json!(0).into()),
        ViewFilterCondition::new("Status", "intersects", json!(["Todo"]).into()),
        ViewFilterCondition::new("Reviewers", "intersects", json!([{"id":"ou_test"}]).into()),
    ])
    .logic(ViewFilterLogic::Or);
    let saved = views
        .set_filter("b", "t", "v", &filter, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(saved.logic.as_deref(), Some("or"));
    assert_eq!(saved.extra["future"].as_bool(), Some(true));
    let conditions = saved.conditions.unwrap();
    assert_eq!(conditions[0]["field_name"], "Owner");
    assert_eq!(conditions[1][2], 0);
    let clear = SetViewFilterReqBody::new([]);
    let cleared = views
        .set_filter("b", "t", "v", &clear, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(cleared.conditions.unwrap().is_empty());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let path = "PUT /open-apis/base/v3/bases/b/tables/t/views/v/filter";
    check_write(
        &requests[0],
        path,
        "tenant",
        Some(json!({
            "logic":"or", "conditions":[
                ["Owner","empty"],["Due","non_empty"],["Done","==",false],["Count",">",0],
                ["Status","intersects",["Todo"]],["Reviewers","intersects",[{"id":"ou_test"}]]
            ]
        })),
    );
    check_write(&requests[1], path, "user", Some(json!({"conditions":[]})));
    server.abort();
}

fn rules(count: usize) -> Vec<ViewOrderRule> {
    (0..count)
        .map(|i| ViewOrderRule::new(format!("F{i}"), i % 2 != 0))
        .collect()
}

#[tokio::test]
async fn sort_and_group_wrap_ordered_requests_but_decode_bare_arrays() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!([{"field":"fld_a","desc":false},{"field":"fld_b","desc":true}])),
        success(json!([{"field":"fld_c","desc":false,"future":42}])),
        success(json!([])),
        success(json!([])),
    ])
    .await;
    let sdk = client(addr);
    let views = sdk.base_v3().view;
    let sort = SetViewSortReqBody::new(rules(10));
    let group = SetViewGroupReqBody::new(rules(3));
    let order = views
        .set_sort("b", "t", "v", &sort, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(order[0].desc, Some(false));
    assert_eq!(order[1].field.as_deref(), Some("fld_b"));
    let levels = views
        .set_group("b", "t", "v", &group, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(levels[0].extra["future"].as_u64(), Some(42));
    let clear_sort = SetViewSortReqBody::new([]);
    let clear_group = SetViewGroupReqBody::new([]);
    assert!(
        views
            .set_sort("b", "t", "v", &clear_sort, &tenant())
            .await
            .unwrap()
            .data
            .unwrap()
            .is_empty()
    );
    assert!(
        views
            .set_group("b", "t", "v", &clear_group, &user())
            .await
            .unwrap()
            .data
            .unwrap()
            .is_empty()
    );

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    let sort = "PUT /open-apis/base/v3/bases/b/tables/t/views/v/sort";
    let group = "PUT /open-apis/base/v3/bases/b/tables/t/views/v/group";
    let expected: Vec<_> = (0..10)
        .map(|i| json!({"field":format!("F{i}"),"desc": i%2==1}))
        .collect();
    check_write(
        &requests[0],
        sort,
        "user",
        Some(json!({"sort_config":expected})),
    );
    check_write(
        &requests[1],
        group,
        "tenant",
        Some(json!({"group_config": &expected[..3]})),
    );
    check_write(
        &requests[2],
        sort,
        "tenant",
        Some(json!({"sort_config":[]})),
    );
    check_write(
        &requests[3],
        group,
        "user",
        Some(json!({"group_config":[]})),
    );
    server.abort();
}

#[tokio::test]
async fn timebar_and_card_send_field_references_and_explicit_null_to_clear() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"start_time":"fld_a","end_time":"fld_b","title":"fld_c"})),
        success(json!({"cover_field":"fld_cover"})),
        success(json!({"cover_field":null})),
    ])
    .await;
    let sdk = client(addr);
    let views = sdk.base_v3().view;
    let fields = SetViewTimebarReqBody::new("Start", "End", "Name");
    let timebar = views
        .set_timebar("b", "t", "Gantt", &fields, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(timebar.start_time.as_deref(), Some("fld_a"));
    assert_eq!(timebar.end_time.as_deref(), Some("fld_b"));
    assert_eq!(timebar.title.as_deref(), Some("fld_c"));
    for (card, expected) in [
        (SetViewCardReqBody::new("Cover"), Some("fld_cover")),
        (SetViewCardReqBody::clear(), None),
    ] {
        let saved = views
            .set_card("b", "t", "Board", &card, &tenant())
            .await
            .unwrap()
            .data
            .unwrap();
        assert_eq!(saved.cover_field.as_deref(), expected);
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check_write(
        &requests[0],
        "PUT /open-apis/base/v3/bases/b/tables/t/views/Gantt/timebar",
        "user",
        Some(json!({"start_time":"Start","end_time":"End","title":"Name"})),
    );
    let path = "PUT /open-apis/base/v3/bases/b/tables/t/views/Board/card";
    check_write(
        &requests[1],
        path,
        "tenant",
        Some(json!({"cover_field":"Cover"})),
    );
    check_write(
        &requests[2],
        path,
        "tenant",
        Some(json!({"cover_field":null})),
    );
    server.abort();
}

#[tokio::test]
async fn invalid_inputs_fail_before_token_resolution_without_exposing_values() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let views = sdk.base_v3().view;
    let opt = RequestOption::default();
    let blank = CreateViewReqBody::new(" ");
    let too_many = SetViewSortReqBody::new(rules(11));
    let too_deep = SetViewGroupReqBody::new(rules(4));
    let bad_rule = SetViewGroupReqBody::new([ViewOrderRule::new("", false)]);
    let bad_date = SetViewTimebarReqBody::new("private-start", "", "Name");
    let bad_card = SetViewCardReqBody::new(" ");
    for error in [
        views.create("b", "t", &blank, &opt).await.unwrap_err(),
        views.rename("b", "t", "v", " ", &opt).await.unwrap_err(),
        views.delete("..", "t", "v", &opt).await.unwrap_err(),
        views.delete("b", " ", "v", &opt).await.unwrap_err(),
        views.delete("b", "t", ".", &opt).await.unwrap_err(),
        views
            .set_sort("b", "t", "v", &too_many, &opt)
            .await
            .unwrap_err(),
        views
            .set_group("b", "t", "v", &too_deep, &opt)
            .await
            .unwrap_err(),
        views
            .set_group("b", "t", "v", &bad_rule, &opt)
            .await
            .unwrap_err(),
        views
            .set_timebar("b", "t", "v", &bad_date, &opt)
            .await
            .unwrap_err(),
        views
            .set_card("b", "t", "v", &bad_card, &opt)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(error, LarkError::IllegalParam(_)));
        assert!(!format!("{error:?}").contains("private-"));
    }
    for condition in [
        ViewFilterCondition::empty(" "),
        ViewFilterCondition::new("Field", " ", json!("private-value").into()),
        ViewFilterCondition::new("Field", "empty", json!(null).into()),
        ViewFilterCondition::new("Field", "non_empty", json!(false).into()),
    ] {
        let filter = SetViewFilterReqBody::new([condition]);
        let error = views
            .set_filter("b", "t", "v", &filter, &opt)
            .await
            .unwrap_err();
        assert!(matches!(error, LarkError::IllegalParam(_)));
        assert!(!format!("{error:?}").contains("private-"));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    for invalid in [
        RequestOption {
            app_access_token: Some("app".into()),
            ..Default::default()
        },
        RequestOption {
            user_access_token: Some(" ".into()),
            ..tenant()
        },
        RequestOption {
            tenant_access_token: Some("".into()),
            ..Default::default()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
        RequestOption {
            headers: Some(headers),
            ..tenant()
        },
    ] {
        assert!(matches!(
            views.delete("b", "t", "v", &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn all_view_writes_are_single_attempt_even_with_managed_credentials() {
    for (status, headers, body) in [
        (
            429,
            "X-Request-Id: safe-id\r\n",
            r#"{"code":321,"msg":"private-limit"}"#,
        ),
        (504, "", ""),
        (307, "Location: /unexpected-replay\r\n", ""),
        (
            200,
            "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
            r#"{"code":99991663,"msg":"private-echo","data":"invalid"}"#,
        ),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![
            http_response(
                200,
                r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
            ),
            http_response_with_headers(status, headers, body),
        ])
        .await;
        let sdk = client(addr);
        let views = sdk.base_v3().view;
        let opt = RequestOption::default();
        let create = CreateViewReqBody::new("Main");
        let filter = SetViewFilterReqBody::new([]);
        let sort = SetViewSortReqBody::new([]);
        let group = SetViewGroupReqBody::new([]);
        let card = SetViewCardReqBody::clear();
        let timebar = SetViewTimebarReqBody::new("Start", "End", "Title");
        for error in [
            views.create("b", "t", &create, &opt).await.unwrap_err(),
            views.rename("b", "t", "v", "New", &opt).await.unwrap_err(),
            views.delete("b", "t", "v", &opt).await.unwrap_err(),
            views
                .set_filter("b", "t", "v", &filter, &opt)
                .await
                .unwrap_err(),
            views
                .set_sort("b", "t", "v", &sort, &opt)
                .await
                .unwrap_err(),
            views
                .set_group("b", "t", "v", &group, &opt)
                .await
                .unwrap_err(),
            views
                .set_timebar("b", "t", "v", &timebar, &opt)
                .await
                .unwrap_err(),
            views
                .set_card("b", "t", "v", &card, &opt)
                .await
                .unwrap_err(),
        ] {
            assert!(!format!("{error:?}").contains("private-"));
            match status {
                429 => assert!(
                    error.status() == Some(429)
                        && error.log_id() == Some("safe-id")
                        && error.api_code() == Some(321)
                ),
                504 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                )),
                307 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 307,
                        ..
                    })
                )),
                _ => {
                    let LarkError::Api(error) = error else {
                        panic!("expected token rejection")
                    };
                    assert_eq!(error.code, 99991663);
                    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
                }
            }
        }
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 9);
        assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
        for req in &requests[1..] {
            assert!(req.contains("authorization: Bearer managed\r\n"));
        }
        server.abort();
    }
}

#[tokio::test]
async fn existing_view_reads_and_visible_fields_keep_configured_retries() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!([{"field":"Due","desc":false}])),
        http_response(504, ""),
        success(json!(["Name", "Due"])),
    ])
    .await;
    let sdk = client(addr);
    let views = sdk.base_v3().view;
    let option = user();
    let sort = views.get_sort("b", "t", "v", &option).await.unwrap();
    assert_eq!(sort.data.unwrap()[0].field.as_deref(), Some("Due"));
    let fields = SetViewVisibleFieldsReqBody::new(["Name", "Due"]);
    let saved = views
        .set_visible_fields("b", "t", "v", &fields, &option)
        .await
        .unwrap();
    assert_eq!(saved.data.unwrap()[1], "Due");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for req in &requests[..2] {
        check(
            req,
            "GET /open-apis/base/v3/bases/b/tables/t/views/v/sort",
            "user",
            None,
        );
    }
    for req in &requests[2..] {
        check(
            req,
            "PUT /open-apis/base/v3/bases/b/tables/t/views/v/visible_fields",
            "user",
            Some(json!({"visible_fields":["Name","Due"]})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn raw_and_typed_view_writes_hide_paths_payloads_and_echoed_errors() {
    use std::sync::Mutex;
    use tracing_subscriber::fmt::MakeWriter;
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"id":"private-id","name":"private-result"})),
        success(json!({"conditions":"private-malformed"})),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":123,"msg":"private-message","error":{"message":"private-detail"}}"#,
        ),
    ])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let views = sdk.base_v3().view;
    let opt = user();
    let created = views
        .create(
            "private-base",
            "open-apis",
            &CreateViewReqBody::new("private-name"),
            &opt,
        )
        .await
        .unwrap();
    assert_eq!(created.data.unwrap().id.as_deref(), Some("private-id"));
    let body = SetViewFilterReqBody::new([ViewFilterCondition::new(
        "private-field",
        "==",
        json!("private-value").into(),
    )]);
    let err = views
        .set_filter("private-base", "private-table", "private-view", &body, &opt)
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Transport(_)));
    assert!(!format!("{err:?}").contains("private-"));
    let raw = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/open-apis"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let routes = [
        (Method::POST, "open-apis/views"),
        (Method::PATCH, "private-table/views/private-view"),
        (Method::DELETE, "private-table/views/private-view/"),
        (Method::PUT, "private-table/views/open-apis/%2e/filter"),
        (Method::PUT, "private-table/views/private-view/./sort"),
        (Method::PUT, "private-table/views/private-view/group"),
        (Method::PUT, "private-table/views/private-view/timebar"),
        (Method::PUT, "private-table/views/private-view/card"),
    ];
    for (method, suffix) in &routes {
        let mut req = ApiReq::new(
            method.clone(),
            format!("/base/v3/bases/private-raw/tables/{suffix}?key=private-key"),
        );
        if method != Method::DELETE {
            req.body = Some(ReqBody::json(&body).unwrap());
        }
        let err = raw
            .raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &opt)
            .await
            .unwrap_err();
        assert!(!format!("{err:?}").contains("private-"));
        let LarkError::Api(error) = err else {
            panic!("expected rejection")
        };
        assert_eq!(error.code, 123);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    {
        let logs = LOGS.lock().unwrap();
        let logs = String::from_utf8_lossy(&logs);
        assert_eq!(
            logs.matches("lark.request method=").count(),
            2 + routes.len()
        );
        assert!(logs.contains("bases/:base_token/tables/:table_id/views/:view_id/group"));
        assert!(logs.contains("bases/:base_token/tables/:table_id/views/:view_id/filter"));
        assert!(!logs.contains("private-"));
    }
    assert!(requests.lock().unwrap()[1].contains("private-value"));
    // Visible fields retain their existing business error messages.
    let visible = SetViewVisibleFieldsReqBody::new(["Name"]);
    let err = views
        .set_visible_fields("b", "t", "v", &visible, &opt)
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Api(error) if error.msg == "private-message"));
    server.abort();
}
