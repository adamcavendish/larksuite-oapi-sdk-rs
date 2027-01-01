mod common;
#[path = "base_v3_table_writes/copy.rs"]
mod copy;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use http::Method;
use larksuite_oapi_sdk_rs::service::base::v3::{
    CopyTableReqBody, CreateTableReqBody, FieldDefinition, FieldOptionDefinition,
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
async fn table_writes_preserve_names_and_order_without_creating_views() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "id":"", "table_id":" tbl_new ", "name":" Tasks ", "primary_field":"fld_title",
            "future":false, "fields":[
                {"id":"fld_title","name":"Title","type":"text"},
                {"field_id":"fld_status","type":"select","options":[{"id":"opt_1","name":"Todo"}]}
            ]
        })),
        success(json!({"id":"tbl_new","name":"New / Name"})),
        success(json!({})),
    ])
    .await;
    let sdk = client(addr);
    let tables = sdk.base_v3().table();
    let mut headers = http::HeaderMap::new();
    headers.insert("x-app-id", "caller".parse().unwrap());
    headers.insert("x-trace", "keep".parse().unwrap());
    let opt = RequestOption {
        headers: Some(headers),
        ..user()
    };
    let status = FieldDefinition::new("Status", "select")
        .multiple(false)
        .options([
            FieldOptionDefinition::new("Todo"),
            FieldOptionDefinition::new("Done")
                .hue("Green")
                .lightness("Light"),
        ])
        .default_value(json!(["Todo"]).into());
    let body = CreateTableReqBody::new(" Tasks ", [FieldDefinition::new("Title", "text"), status]);
    let data = tables
        .create("b/?", &body, &opt)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.table.id.as_deref(), Some("tbl_new"));
    assert_eq!(data.table.name.as_deref(), Some(" Tasks "));
    assert_eq!(data.table.primary_field.as_deref(), Some("fld_title"));
    assert_eq!(data.table.extra["future"].as_bool(), Some(false));
    assert!(!data.table.extra.contains_key("fields"));
    let fields = data.fields.unwrap();
    assert_eq!(fields[0].id.as_deref(), Some("fld_title"));
    assert_eq!(fields[1].id.as_deref(), Some("fld_status"));
    assert_eq!(
        fields[1].options.as_ref().unwrap()[0].id.as_deref(),
        Some("opt_1")
    );
    assert_eq!(opt.headers.unwrap()["x-app-id"], "caller");
    let renamed = tables
        .rename("b", " Tasks ", "New / Name", &tenant())
        .await
        .unwrap();
    assert_eq!(renamed.data.unwrap().name.as_deref(), Some("New / Name"));
    assert!(
        tables
            .delete("b", "New / Name", &user())
            .await
            .unwrap()
            .success()
    );

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].contains("x-trace: keep\r\n"));
    check_write(
        &requests[0],
        "POST /open-apis/base/v3/bases/b%2F%3F/tables",
        "user",
        Some(json!({
            "name":" Tasks ", "fields":[
                {"name":"Title","type":"text"},
                {"name":"Status","type":"select","multiple":false,"options":[
                    {"name":"Todo"},{"name":"Done","hue":"Green","lightness":"Light"}
                ], "default_value":["Todo"]}
            ]
        })),
    );
    check_write(
        &requests[1],
        "PATCH /open-apis/base/v3/bases/b/tables/%20Tasks%20",
        "tenant",
        Some(json!({"name":"New / Name"})),
    );
    check_write(
        &requests[2],
        "DELETE /open-apis/base/v3/bases/b/tables/New%20%2F%20Name",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn fields_use_individual_definitions_and_explicit_null_for_clearing() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(
            json!({"field_id":"fld_x","field_name":" Budget ","type":"number","default_value":0}),
        ),
        success(json!({"id":"fld_x","name":"Total","type":"number","style":{"precision":0}})),
        success(json!({"id":"fld_y","name":"Owner","type":"select"})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let sdk = client(addr);
    let fields = sdk.base_v3().field();
    let budget = FieldDefinition::new(" Budget ", "number").default_value(json!(0).into());
    let created = fields
        .create("b", "Q/#", &budget, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(created.id.as_deref(), Some("fld_x"));
    assert_eq!(created.name.as_deref(), Some(" Budget "));
    assert_eq!(created.extra["default_value"].as_u64(), Some(0));

    let total = FieldDefinition::new("Total", "number")
        .description("Amount")
        .setting("style", json!({"precision":0}).into())
        .setting("future", json!(false).into())
        .clear_default_value();
    let saved = fields
        .update("b", "t", "Cost /#", &total, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(saved.field_type.as_deref(), Some("number"));
    assert_eq!(saved.extra["style"]["precision"], 0);
    let owner = FieldDefinition::new("Owner", "select").setting(
        "dynamic_options_source",
        json!({"table_id":"t","field_id":"fld_source"}).into(),
    );
    fields.create("b", "t", &owner, &user()).await.unwrap();
    assert!(
        fields
            .delete("b", "t", "fld_x", &tenant())
            .await
            .unwrap()
            .success()
    );

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check_write(
        &requests[0],
        "POST /open-apis/base/v3/bases/b/tables/Q%2F%23/fields",
        "tenant",
        Some(json!({"name":" Budget ","type":"number","default_value":0})),
    );
    check_write(
        &requests[1],
        "PUT /open-apis/base/v3/bases/b/tables/t/fields/Cost%20%2F%23",
        "user",
        Some(json!({
            "name":"Total", "type":"number", "description":"Amount",
            "style":{"precision":0}, "future":false, "default_value":null
        })),
    );
    check_write(
        &requests[2],
        "POST /open-apis/base/v3/bases/b/tables/t/fields",
        "user",
        Some(json!({
            "name":"Owner", "type":"select",
            "dynamic_options_source":{"table_id":"t","field_id":"fld_source"}
        })),
    );
    check_write(
        &requests[3],
        "DELETE /open-apis/base/v3/bases/b/tables/t/fields/fld_x",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn select_options_at_the_limit_are_sent_in_order_in_one_request() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"id":"fld_status"}))]).await;
    let sdk = client(addr);
    let options = (0..10_000).map(|i| FieldOptionDefinition::new(format!("Option {i}")));
    let select = FieldDefinition::new("Status", "select").options(options);
    sdk.base_v3()
        .field()
        .create("b", "t", &select, &user())
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let (_, body) = requests[0].split_once("\r\n\r\n").unwrap();
    let sent: Value = serde_json::from_str(body).unwrap();
    let options = sent["options"].as_array().unwrap();
    assert_eq!(options.len(), 10_000);
    assert_eq!(options[0]["name"], "Option 0");
    assert_eq!(options[9_999]["name"], "Option 9999");
    server.abort();
}

#[tokio::test]
async fn binding_and_unbinding_only_write_the_rule_for_the_supplied_id() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"id":"fld_run","name":"Run","type":"button"})),
        success(
            json!({"table_id":"tbl_1","field_id":"fld_run","workflow_id":"wkf_1","bound":true}),
        ),
        success(json!({"table_id":"tbl_1","field_id":"fld_run","workflow_id":"","bound":false})),
    ])
    .await;
    let sdk = client(addr);
    let fields = sdk.base_v3().field();
    let button = FieldDefinition::button("Run", "Start");
    let id = fields
        .create("b", "tbl_1", &button, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .id
        .unwrap();
    let bound = fields
        .bind_button_rule("b", "tbl_1", &id, " wkf_1 ", &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(bound.bound, Some(true));
    assert_eq!(bound.workflow_id.as_deref(), Some("wkf_1"));
    assert_eq!(bound.field_id.as_deref(), Some("fld_run"));
    let cleared = fields
        .unbind_button_rule("b", "tbl_1", &id, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(cleared.bound, Some(false));
    assert_eq!(cleared.workflow_id.as_deref(), Some(""));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check_write(
        &requests[0],
        "POST /open-apis/base/v3/bases/b/tables/tbl_1/fields",
        "user",
        Some(json!({"name":"Run","type":"button","button_config":{"title":"Start"}})),
    );
    let path = "PUT /open-apis/base/v3/bases/b/tables/tbl_1/fields/fld_run/button_rule";
    check_write(
        &requests[1],
        path,
        "user",
        Some(json!({"workflow_id":"wkf_1"})),
    );
    check_write(
        &requests[2],
        path,
        "tenant",
        Some(json!({"workflow_id":""})),
    );
    server.abort();
}

fn assert_invalid(error: LarkError) {
    assert!(matches!(error, LarkError::IllegalParam(_)));
    assert!(!format!("{error:?}").contains("private-"));
}

#[tokio::test]
async fn invalid_definitions_and_references_fail_before_token_resolution() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let base = sdk.base_v3();
    let fields = base.field();
    let tables = base.table();
    let opt = RequestOption::default();
    let title = FieldDefinition::new("Title", "text");
    let dynamic = FieldDefinition::new("Status", "select").setting(
        "dynamic_options_source",
        json!({"table_id":"t","field_id":"fld_1"}).into(),
    );
    for body in [
        CreateTableReqBody::new(" ", [title.clone()]),
        CreateTableReqBody::new("Tasks", []),
        CreateTableReqBody::new("Tasks", [title, FieldDefinition::new("private-name", "")]),
    ] {
        assert_invalid(tables.create("b", &body, &opt).await.unwrap_err());
    }
    for definition in [
        FieldDefinition::new(" ", "text"),
        FieldDefinition::new("Name", " "),
        FieldDefinition::button("Run", " "),
        FieldDefinition::new("Run", "button"),
        FieldDefinition::new("Status", "select").options([FieldOptionDefinition::new(" ")]),
        FieldDefinition::new("Status", "select")
            .options(vec![FieldOptionDefinition::new("Todo"); 10_001]),
        dynamic.clone().options([]),
        dynamic.clone().default_value(json!(["Todo"]).into()),
    ] {
        assert_invalid(
            fields
                .create("b", "t", &definition, &opt)
                .await
                .unwrap_err(),
        );
    }
    for key in [
        " ",
        "name",
        "type",
        "description",
        "multiple",
        "options",
        "default_value",
        "workflow_id",
    ] {
        let bad = FieldDefinition::new("Title", "text").setting(key, json!("private-data").into());
        assert_invalid(fields.update("b", "t", "f", &bad, &opt).await.unwrap_err());
    }
    assert_invalid(
        fields
            .update("b", "t", "f", &dynamic, &opt)
            .await
            .unwrap_err(),
    );
    assert_invalid(tables.rename("b", "t", " ", &opt).await.unwrap_err());
    assert_invalid(tables.delete("..", "t", &opt).await.unwrap_err());
    assert_invalid(tables.delete("b", " ", &opt).await.unwrap_err());
    assert_invalid(fields.delete("b", "t", ".", &opt).await.unwrap_err());
    for field_id in ["", "fld", "private-name", "fld bad"] {
        assert_invalid(
            fields
                .unbind_button_rule("b", "t", field_id, &opt)
                .await
                .unwrap_err(),
        );
        assert_invalid(
            fields
                .bind_button_rule("b", "t", field_id, "wkf_1", &opt)
                .await
                .unwrap_err(),
        );
    }
    for workflow_id in ["", " ", "wkf", "12345", "private-name", "wkf bad"] {
        assert_invalid(
            fields
                .bind_button_rule("b", "t", "fld_x", workflow_id, &opt)
                .await
                .unwrap_err(),
        );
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
        assert_invalid(
            fields
                .delete("b", "t", "fld_1", &invalid)
                .await
                .unwrap_err(),
        );
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn managed_tokens_never_cause_a_table_or_field_write_to_replay() {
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
        let tables = sdk.base_v3().table();
        let fields = sdk.base_v3().field();
        let opt = RequestOption::default();
        let field = FieldDefinition::new("Title", "text");
        let table = CreateTableReqBody::new("Tasks", [field.clone()]);
        let copy = CopyTableReqBody::new("Template");
        for error in [
            tables.create("b", &table, &opt).await.unwrap_err(),
            tables.copy("b", "t", &copy, &opt).await.unwrap_err(),
            tables.rename("b", "t", "New", &opt).await.unwrap_err(),
            tables.delete("b", "t", &opt).await.unwrap_err(),
            fields.create("b", "t", &field, &opt).await.unwrap_err(),
            fields
                .update("b", "t", "f", &field, &opt)
                .await
                .unwrap_err(),
            fields.delete("b", "t", "f", &opt).await.unwrap_err(),
            fields
                .bind_button_rule("b", "t", "fld_1", "wkf_1", &opt)
                .await
                .unwrap_err(),
            fields
                .unbind_button_rule("b", "t", "fld_1", &opt)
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
        assert_eq!(requests.len(), 10);
        assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
        for req in &requests[1..] {
            assert!(req.contains("authorization: Bearer managed\r\n"));
        }
        server.abort();
    }
}

#[tokio::test]
async fn raw_and_typed_requests_hide_schema_data_and_preserve_adjacent_error_contracts() {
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
        success(json!({"bound":"private-malformed"})),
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
    let opt = user();
    let field =
        FieldDefinition::new("private-name", "text").default_value(json!("private-value").into());
    let body = CreateTableReqBody::new("private-table", [field]);
    let data = sdk
        .base_v3()
        .table()
        .create("private-base", &body, &opt)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.table.id.as_deref(), Some("private-id"));
    assert!(data.fields.is_none());
    let err = sdk
        .base_v3()
        .field()
        .bind_button_rule(
            "private-base",
            "open-apis",
            "fld_private-field",
            "wkf_private-workflow",
            &opt,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Transport(_)));
    assert!(!format!("{err:?}").contains("private-"));

    let tables = sdk.base_v3().table();
    let copy = CopyTableReqBody::new("private-destination");
    for err in [
        tables
            .copy("private-base", "private-source", &copy, &opt)
            .await
            .unwrap_err(),
        tables
            .get_copy_status("private-base", "private-task", &opt)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::Api(_)));
        assert!(!format!("{err:?}").contains("private-"));
    }

    let raw = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/open-apis"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let routes = [
        (Method::POST, "tables"),
        (Method::POST, "tables/open-apis/%2e/copy"),
        (Method::POST, "./copy_table_state/"),
        (Method::PATCH, "tables/private-table"),
        (Method::DELETE, "tables/private-table/"),
        (Method::POST, "tables/open-apis/fields"),
        (Method::PUT, "tables/private-table/./fields/private-field"),
        (Method::DELETE, "tables/private-table/fields/open-apis"),
        (
            Method::PUT,
            "tables/private-table/fields/private-field/%2e/button_rule",
        ),
    ];
    for (method, suffix) in &routes {
        let mut req = ApiReq::new(
            method.clone(),
            format!("/base/v3/bases/private-raw/{suffix}?key=private-key"),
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
            4 + routes.len()
        );
        assert!(logs.contains("bases/:base_token/tables/:table_id/copy"));
        assert!(logs.contains("bases/:base_token/copy_table_state"));
        assert!(logs.contains("bases/:base_token/tables/:table_id/fields/:field_id/button_rule"));
        assert!(!logs.contains("private-"));
    }
    assert!(requests.lock().unwrap()[0].contains("private-value"));
    for suffix in ["field_extensions", "options", "button_rule/other"] {
        let req = ApiReq::new(
            Method::PUT,
            format!("/base/v3/bases/b/tables/t/fields/f/{suffix}"),
        );
        let err = raw
            .raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &opt)
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::Api(error) if error.msg == "private-message"));
    }
    server.abort();
}
