mod common;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::service::base::v3::{
    BaseField, ListBaseTemplateQuery, SchemaPage, TableList, ViewList,
};
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, LarkClient, LarkError, RequestOption};
use serde_json::json;

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("cli_example", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(2)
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

fn check_reads(requests: &[String], paths: &[&str], token: &str) {
    assert_eq!(requests.len(), paths.len());
    for (request, path) in requests.iter().zip(paths) {
        check(
            request,
            &format!("GET /open-apis/base/v3/bases/{path}"),
            token,
            None,
        );
        let app_ids: Vec<_> = request
            .lines()
            .filter_map(|line| line.strip_prefix("x-app-id: "))
            .collect();
        assert_eq!(app_ids, ["cli_example"]);
    }
}

#[tokio::test]
async fn base_and_table_reads_preserve_headers_and_never_fetch_related_collections() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!({"base_token":"bas","name":"Projects","url":"https://example.org","extra_key":false})),
        success(json!({"tables":[{"id":"tbl_1","name":"Orders"}],"total":"9"})),
        success(json!({"id":"tbl_1","name":"Orders","primary_field":"fld_title"})),
    ]).await;
    let mut headers = http::HeaderMap::new();
    headers.insert("x-app-id", "client-override".parse().unwrap());
    let client = LarkClient::builder("cli_example", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .max_attempts(2)
        .build()
        .unwrap();
    let base = client.base_v3();
    headers.insert("x-app-id", "override".parse().unwrap());
    headers.insert("x-trace", "kept".parse().unwrap());
    let option = RequestOption {
        headers: Some(headers),
        ..user()
    };
    let info = base.get("b /?#%", &option).await.unwrap().data.unwrap();
    assert_eq!(info.base_token.as_deref(), Some("bas"));
    assert_eq!(info.name.as_deref(), Some("Projects"));
    assert_eq!(info.url.as_deref(), Some("https://example.org"));
    assert_eq!(info.extra["extra_key"].as_bool(), Some(false));
    let tables = base
        .table()
        .list("bas", SchemaPage::new(), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(tables.total, Some(9));
    assert_eq!(tables.tables.unwrap()[0].id.as_deref(), Some("tbl_1"));
    let table = base
        .table()
        .get("bas", "Sales /?#%", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(table.primary_field.as_deref(), Some("fld_title"));
    assert_eq!(option.headers.as_ref().unwrap()["x-app-id"], "override");
    let requests = requests.lock().unwrap();
    check_reads(
        &requests,
        &[
            "b%20%2F%3F%23%25",
            "b%20%2F%3F%23%25",
            "bas/tables?limit=300&offset=0",
            "bas/tables/Sales%20%2F%3F%23%25",
        ],
        "user",
    );
    assert!(requests.iter().all(|req| req.contains("x-trace: kept\r\n")));
    server.abort();
}

#[test]
fn table_pages_accept_alternate_envelopes_without_inventing_totals() {
    for data in [
        json!({"items":[{"table_id":"tbl","table_name":"A"}]}),
        json!({"tables":[], "items":[{"id":"tbl","name":"A"}]}),
        json!({"id":"tbl","name":"A"}),
        json!({"id":"","table_id":"tbl","name":null,"table_name":"A"}),
        json!({"tables":[{"id":"tbl","table_id":"other","name":"A","table_name":"B"}]}),
    ] {
        let page: TableList = serde_json::from_value(data).unwrap();
        let tables = page.tables.unwrap();
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].id.as_deref(), Some("tbl"));
        assert_eq!(tables[0].name.as_deref(), Some("A"));
        assert!(page.total.is_none());
    }
    let empty: TableList = serde_json::from_value(json!({"tables":[],"total":0})).unwrap();
    assert!(empty.tables.unwrap().is_empty());
    assert_eq!(empty.total, Some(0));
    let missing: TableList = serde_json::from_value(json!({})).unwrap();
    assert!(missing.tables.is_none() && missing.total.is_none());
    let blank: TableList = serde_json::from_value(json!({"tables":[], "id":" "})).unwrap();
    assert!(blank.tables.unwrap().is_empty());
}

#[test]
fn schema_reads_prefer_short_keys_and_fall_back_without_losing_extra_settings() {
    let field: BaseField = serde_json::from_value(json!({
        "id":"fld_primary", "field_id":"fld_other", "name":" Keep ", "field_name":"Other",
        "type":"future", "setting":{"enabled":true}
    }))
    .unwrap();
    assert_eq!(field.id.as_deref(), Some("fld_primary"));
    assert_eq!(field.name.as_deref(), Some(" Keep "));
    assert_eq!(field.extra.len(), 1);
    assert_eq!(field.extra["setting"]["enabled"], true);

    let page: ViewList = serde_json::from_value(json!({"views":[
        {"id":null, "view_id":"vew_a", "name":"", "view_name":"Grid", "color":3},
        {"id":"vew_b", "view_id":"vew_b", "name":"Plan", "view_name":"Other"}
    ]}))
    .unwrap();
    let views = page.views.unwrap();
    assert_eq!(views[0].id.as_deref(), Some("vew_a"));
    assert_eq!(views[0].name.as_deref(), Some("Grid"));
    assert_eq!(views[0].extra.len(), 1);
    assert_eq!(views[0].extra["color"].as_u64(), Some(3));
    assert_eq!(views[1].id.as_deref(), Some("vew_b"));
    assert_eq!(views[1].name.as_deref(), Some("Plan"));
}

#[tokio::test]
async fn fields_preserve_type_specific_settings_and_use_canonical_button_ids() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"fields":[{
            "field_id":"fld_a","field_name":"Color","type":"select","multiple":false,
            "options":[{"id":"opt","name":"Red","hue":"Red","lightness":"Light"}],
            "default_value":["Red"]
        }],"total":13})),
        success(
            json!({"id":"  ","field_id":" fld_btn ","name":"","field_name":"Run","type":"button"}),
        ),
        success(json!({"options":[{"id":"opt","name":"红","color":3}],"total":"1"})),
        success(json!({"options":[]})),
        success(json!({"field_id":"fld_btn","bound":false,"target":null})),
        success(
            json!({"field_id":"fld_btn","bound":true,"target":{"type":"workflow","id":"wkf_1"}}),
        ),
    ])
    .await;
    let client = client(addr);
    let fields = client.base_v3().field();
    let option = tenant();
    let page = SchemaPage::new().offset(3).limit(10);
    let list = fields
        .list("b", "t", page, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(list.total, Some(13));
    let first = &list.fields.unwrap()[0];
    assert_eq!(first.id.as_deref(), Some("fld_a"));
    assert_eq!(first.name.as_deref(), Some("Color"));
    assert_eq!(first.field_type.as_deref(), Some("select"));
    assert_eq!(first.multiple, Some(false));
    let option_def = &first.options.as_ref().unwrap()[0];
    assert_eq!(option_def.id.as_deref(), Some("opt"));
    assert_eq!(option_def.hue.as_deref(), Some("Red"));
    assert_eq!(first.extra["default_value"][0], "Red");
    let button = fields
        .get("b", "t", "Run/now", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(button.name.as_deref(), Some("Run"));
    let id = button.id.unwrap();
    let options = fields
        .search_options("b", "t", "Color", Some(" 红 &+ "), page, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(options.total, Some(1));
    let red = &options.options.unwrap()[0];
    assert_eq!(red.name.as_deref(), Some("红"));
    assert_eq!(red.extra["color"].as_u64(), Some(3));
    let empty = fields
        .search_options("b", "t", "fld_a", Some(" "), SchemaPage::new(), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(empty.options.unwrap().is_empty());
    assert!(empty.total.is_none());
    let unbound = fields
        .get_button_rule("b", "t", &id, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(unbound.bound, Some(false));
    assert!(unbound.target.is_none());
    let bound = fields
        .get_button_rule("b", "t", &id, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(bound.target.unwrap().id.as_deref(), Some("wkf_1"));
    check_reads(
        &requests.lock().unwrap(),
        &[
            "b/tables/t/fields?limit=10&offset=3",
            "b/tables/t/fields/Run%2Fnow",
            "b/tables/t/fields/Color/options?limit=10&offset=3&query=%E7%BA%A2+%26%2B",
            "b/tables/t/fields/fld_a/options?limit=30&offset=0",
            "b/tables/t/fields/fld_btn/button_rule",
            "b/tables/t/fields/fld_btn/button_rule",
        ],
        "tenant",
    );
    server.abort();
}

#[tokio::test]
async fn view_settings_keep_arrays_in_priority_order_and_accept_new_view_types() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"views":[{"view_id":"v","view_name":"Roadmap","type":"future"}],"total":7})),
        success(json!({"id":"v","name":"Roadmap","type":"grid"})),
        success(json!({"logic":"and","conditions":[{"field_name":"Status"},["Done","=",false]]})),
        success(json!([{"field":"Owner","desc":false},{"field":"Date","desc":true}])),
        success(json!([{"field":"Status","desc":false}])),
        success(json!({"start_time":"start","end_time":"end","title":"title"})),
        success(json!({"cover_field":"image"})),
    ])
    .await;
    let client = client(addr);
    let views = client.base_v3().view;
    let option = user();
    let data = views
        .list("b", "t", SchemaPage::new().offset(4), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.total, Some(7));
    let view = &data.views.unwrap()[0];
    assert_eq!(view.view_type.as_deref(), Some("future"));
    assert_eq!(view.id.as_deref(), Some("v"));
    let info = views
        .get("b", "t", "Q1/2", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(info.name.as_deref(), Some("Roadmap"));
    let filter = views
        .get_filter("b", "t", "v", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    let conditions = filter.conditions.unwrap();
    assert_eq!(conditions[0]["field_name"], "Status");
    assert_eq!(conditions[1][2], false);
    let sort = views
        .get_sort("b", "t", "v", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(sort[0].field.as_deref(), Some("Owner"));
    assert_eq!(sort[1].desc, Some(true));
    let group = views
        .get_group("b", "t", "v", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(group[0].desc, Some(false));
    let timebar = views
        .get_timebar("b", "t", "v", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(timebar.start_time.as_deref(), Some("start"));
    assert_eq!(timebar.end_time.as_deref(), Some("end"));
    let card = views
        .get_card("b", "t", "v", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(card.cover_field.as_deref(), Some("image"));
    check_reads(
        &requests.lock().unwrap(),
        &[
            "b/tables/t/views?limit=100&offset=4",
            "b/tables/t/views/Q1%2F2",
            "b/tables/t/views/v/filter",
            "b/tables/t/views/v/sort",
            "b/tables/t/views/v/group",
            "b/tables/t/views/v/timebar",
            "b/tables/t/views/v/card",
        ],
        "user",
    );
    server.abort();
}

#[tokio::test]
async fn invalid_inputs_do_not_trigger_token_or_schema_requests() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client(addr);
    let base = client.base_v3();
    let option = RequestOption::default();
    let page = SchemaPage::new();
    for err in [
        base.get(" ", &option).await.unwrap_err(),
        base.get("templates", &option).await.unwrap_err(),
        base.table().get("b", "..", &option).await.unwrap_err(),
        base.field().get("b", "t", ".", &option).await.unwrap_err(),
        base.field()
            .get_button_rule("b", "t", "Run", &option)
            .await
            .unwrap_err(),
        base.view
            .get_filter("b", "t", "", &option)
            .await
            .unwrap_err(),
        base.table()
            .list("b", page.limit(0), &option)
            .await
            .unwrap_err(),
        base.field()
            .list("b", "t", page.limit(301), &option)
            .await
            .unwrap_err(),
        base.field()
            .search_options("b", "t", "f", None, page.limit(201), &option)
            .await
            .unwrap_err(),
        base.view
            .list("b", "t", page.limit(201), &option)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    for invalid in [
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            tenant_access_token: Some("".into()),
            ..Default::default()
        },
        RequestOption {
            app_access_token: Some("app".into()),
            ..Default::default()
        },
        RequestOption {
            headers: Some(headers.clone()),
            ..tenant()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
    ] {
        assert!(matches!(
            base.get("b", &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let manual = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    assert!(matches!(
        manual.base_v3().get("b", &option).await,
        Err(LarkError::IllegalParam(_))
    ));
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    assert!(matches!(
        overridden.base_v3().get("b", &user()).await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn schema_reads_support_managed_tenant_tokens() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        success(json!({"fields":[]})),
    ])
    .await;
    let client = client(addr);
    let page = client
        .base_v3()
        .field()
        .list("b", "t", SchemaPage::new(), &RequestOption::default())
        .await
        .unwrap();
    assert!(page.success());
    let requests = requests.lock().unwrap();
    assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    check_reads(
        &requests[1..],
        &["b/tables/t/fields?limit=300&offset=0"],
        "managed",
    );
    server.abort();
}

#[tokio::test]
async fn diagnostics_protect_schema_reads_without_changing_adjacent_apis() {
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
        success(json!({"options":[{"name":"private-name"}]})),
        success(json!({"tables":"private-malformed"})),
        success(json!({"fields":[{"name":"private-raw-field"}]})),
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
    let base = sdk.base_v3();
    let page = SchemaPage::new();
    let opt = user();
    let data = base
        .field()
        .search_options(
            "private-doc",
            "private-table",
            "private-field",
            Some("private-query"),
            page,
            &opt,
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        data.options.unwrap()[0].name.as_deref(),
        Some("private-name")
    );
    let err = base
        .table()
        .list("private-doc", page, &opt)
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Transport(_)));
    assert!(!format!("{err:?}").contains("private-"));
    // A resource can itself be named "open-apis". It must not restart the route.
    let req = ApiReq::new(
        http::Method::GET,
        "/open-apis/base/v3/bases/private-doc/tables/open-apis/fields",
    );
    let (_, response) = sdk
        .raw_request_typed_with_token::<serde_json::Value>(req, AccessTokenType::User, &opt)
        .await
        .unwrap();
    assert_eq!(
        response.data.unwrap()["fields"][0]["name"],
        "private-raw-field"
    );
    let raw = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/open-apis"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let routes = [
        "",
        "/tables",
        "/tables/private-t",
        "/tables/private-t/fields",
        "/tables/private-t/fields/private-f",
        "/tables/private-t/fields/private-f/options",
        "/tables/private-t/fields/private-f/button_rule",
        "/tables/private-t/views",
        "/tables/private-t/views/private-v",
        "/tables/private-t/views/private-v/./filter",
        "/tables/private-t/views/private-v/group",
        "/tables/private-t/views/private-v/sort",
        "/tables/private-t/views/private-v/card",
        "/tables/private-t/views/private-v/timebar",
        "/tables/open-apis/fields",
        "/tables/private-t/fields/open-apis/options",
        "/tables/private-t/views/open-apis/%2e/filter",
    ];
    for suffix in routes {
        let req = ApiReq::new(
            http::Method::GET,
            format!("/base/v3/bases/private-raw{suffix}?test=private-query"),
        );
        let err = raw
            .raw_request_typed_with_token::<serde_json::Value>(req, AccessTokenType::User, &opt)
            .await
            .unwrap_err();
        assert!(!format!("{err:?}").contains("private-"));
        let LarkError::Api(error) = err else {
            panic!("expected business error")
        };
        assert_eq!(error.code, 123);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    {
        let logs = LOGS.lock().unwrap();
        let logs = String::from_utf8_lossy(&logs);
        assert_eq!(
            logs.matches("lark.request method=").count(),
            3 + routes.len()
        );
        assert!(logs.contains("bases/:base_token/tables/:table_id/fields/:field_id/options"));
        assert!(logs.contains("bases/:base_token/tables/:table_id/fields/:field_id/button_rule"));
        assert!(logs.contains("bases/:base_token/tables/:table_id/views/:view_id/filter"));
        assert!(!logs.contains("private-"));
    }
    assert!(requests.lock().unwrap()[0].contains("query=private-query"));
    // Existing template and visible-field reads retain their error messages.
    for err in [
        base.template
            .list(&ListBaseTemplateQuery::new(), &opt)
            .await
            .unwrap_err(),
        base.template.list_categories(&opt).await.unwrap_err(),
        base.view
            .get_visible_fields("b", "t", "v", &opt)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err,LarkError::Api(error) if error.msg=="private-message"));
    }
    server.abort();
}
