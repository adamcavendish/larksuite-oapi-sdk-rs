mod common;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use http::Method;
use larksuite_oapi_sdk_rs::service::base::v3::{
    BatchCreateRecordReqBody, BatchDeleteRecordReqBody, BatchGetRecordReqBody,
    BatchUpdateRecordReqBody, ListRecordHistoryQuery, RecordFields,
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

fn fields() -> RecordFields {
    RecordFields::from([("Name".into(), json!("Alice").into())])
}

fn check_app_id(request: &str) {
    let values: Vec<_> = request
        .lines()
        .filter_map(|line| line.strip_prefix("x-app-id: "))
        .collect();
    assert_eq!(values, ["cli_example"]);
}

#[tokio::test]
async fn batch_get_keeps_service_order_missing_records_and_dynamic_cells() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!({
            "record_id_list":["rec_b","rec_a"], "record_not_found":["rec_c"],
            "fields":["Name","Owner"], "field_id_list":["fld_1","fld_2"],
            "field_type_list":["text","future"], "timezone":"Asia/Shanghai","rev":7,
            "data":[["Bob",null],["Alice",[{"id":"ou_test"}]]],
            "ignored_fields":[{"name":"Old","reason":"not available"}],
            "query_context":{"future":true}
        })),
        success(json!({"record_id_list":[],"data":[],"record_not_found":["missing"]})),
    ])
    .await;
    let sdk = client(addr);
    let records = sdk.base_v3().record;
    let mut headers = http::HeaderMap::new();
    headers.insert("x-app-id", "wrong".parse().unwrap());
    headers.insert("x-trace", "kept".parse().unwrap());
    let option = RequestOption {
        headers: Some(headers),
        ..user()
    };
    let selection = BatchGetRecordReqBody::new([" rec_a ", "rec_b", "rec_c"])
        .select_fields([" Name ", "Owner", "Old"]);
    let data = records
        .batch_get("base/?", "Sales /?#%", &selection, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.record_id_list.unwrap(), ["rec_b", "rec_a"]);
    assert_eq!(data.record_not_found.unwrap(), ["rec_c"]);
    assert_eq!(data.fields.unwrap(), ["Name", "Owner"]);
    assert_eq!(data.field_id_list.unwrap(), ["fld_1", "fld_2"]);
    assert_eq!(data.field_type_list.unwrap(), ["text", "future"]);
    assert_eq!(data.ignored_fields.unwrap()[0].name.as_deref(), Some("Old"));
    assert_eq!(data.timezone.as_deref(), Some("Asia/Shanghai"));
    assert_eq!(data.rev, Some(7));
    assert_eq!(data.extra["query_context"]["future"], true);
    let rows = data.data.unwrap();
    assert_eq!(rows[0][0].as_str(), Some("Bob"));
    assert!(rows[0][1].is_null());
    assert_eq!(rows[1][1][0]["id"], "ou_test");
    let empty = records
        .batch_get(
            "b",
            "t",
            &BatchGetRecordReqBody::new(["missing"]),
            &tenant(),
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(empty.data.unwrap().is_empty());
    assert_eq!(empty.record_not_found.unwrap(), ["missing"]);
    assert_eq!(option.headers.as_ref().unwrap()["x-app-id"], "wrong");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in &requests[..2] {
        check(
            request,
            "POST /open-apis/base/v3/bases/base%2F%3F/tables/Sales%20%2F%3F%23%25/records/batch_get",
            "user",
            Some(
                json!({"record_id_list":["rec_a","rec_b","rec_c"],"select_fields":["Name","Owner","Old"]}),
            ),
        );
        check_app_id(request);
        assert!(request.contains("x-trace: kept\r\n"));
    }
    check(
        &requests[2],
        "POST /open-apis/base/v3/bases/b/tables/t/records/batch_get",
        "tenant",
        Some(json!({"record_id_list":["missing"]})),
    );
    server.abort();
}

#[tokio::test]
async fn record_history_uses_version_cursors_and_preserves_null_changes() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        success(json!({
            "items": [{
                "version": 9007199254740994_i64,
                "activity_type": "update",
                "operator": "Owner",
                "create_time": 1774196856,
                "field_changes": [{
                    "field_name": "Status", "field_id": "fld_a", "field_type": "select",
                    "before": ["Ready"], "after": null
                }, {"field_name": "Count", "after": 0}]
            }, {"activity_type": "future", "field_changes": null, "meta": "kept"}],
            "has_more": true, "next_max_version": 9007199254740993_i64
        })),
        success(json!({"items":[],"has_more":false,"next_max_version":1})),
    ])
    .await;
    let sdk = client(addr);
    let records = sdk.base_v3().record;
    let query = ListRecordHistoryQuery::new("b /", "A & B", "rec+1");
    let page = records
        .list_history(&query, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    let version = page.next_max_version().unwrap();
    assert_eq!(version, 9007199254740993);
    let items = page.items.unwrap();
    assert_eq!(items[0].version, Some(9007199254740994));
    assert_eq!(items[0].operator.as_deref(), Some("Owner"));
    assert_eq!(items[0].create_time, Some(1774196856));
    let changes = items[0].field_changes.as_ref().unwrap();
    assert_eq!(changes[0].before.as_ref().unwrap()[0], "Ready");
    assert!(changes[0].after.as_ref().unwrap().is_null());
    assert!(changes[1].before.is_none());
    assert_eq!(changes[1].after.as_ref().unwrap().as_i64(), Some(0));
    assert_eq!(items[1].activity_type.as_deref(), Some("future"));
    assert_eq!(items[1].extra["meta"].as_str(), Some("kept"));
    let last = records
        .list_history(&query.page_size(50).max_version(version), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(last.next_max_version().is_none());
    assert_eq!(last.next_max_version, Some(1));
    assert!(last.items.unwrap().is_empty());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for req in &requests[..2] {
        check(
            req,
            "GET /open-apis/base/v3/bases/b%20%2F/record_history?page_size=30&record_id=rec%2B1&table_id=A+%26+B",
            "tenant",
            None,
        );
        check_app_id(req);
    }
    check(
        &requests[2],
        "GET /open-apis/base/v3/bases/b%20%2F/record_history?max_version=9007199254740993&page_size=50&record_id=rec%2B1&table_id=A+%26+B",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn record_writes_use_v3_maps_preserve_ignored_fields_and_do_not_invent_results() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"record_id":"rec_a","fields":{"Name":"Alice"}})),
        success(json!({"record_id":"rec_a","fields":{"Owner":null}})),
        success(json!({"record_id_list":["rec_a","rec_b"]})),
        success(json!({"ignored_fields": [{
            "id": "fld_calc", "name": "Calc", "reason": "READONLY", "other": true
        }]})),
        success(json!({})),
        success(json!({"record_id_list":["rec_b"]})),
    ])
    .await;
    let sdk = client(addr);
    let records = sdk.base_v3().record;
    let row = fields();
    let patch = RecordFields::from([
        ("Done".into(), json!(false).into()),
        ("Score".into(), json!(0).into()),
        ("Owner".into(), json!(null).into()),
        ("Notes".into(), json!("").into()),
        ("Tags".into(), json!([]).into()),
        ("Link".into(), json!([{"id":"rec_a"}]).into()),
    ]);
    let expected =
        json!({"Done":false,"Score":0,"Owner":null,"Notes":"","Tags":[],"Link":[{"id":"rec_a"}]});
    let created = records
        .create("b", "t", &row, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(created.record_id.as_deref(), Some("rec_a"));
    assert_eq!(created.fields.unwrap()["Name"].as_str(), Some("Alice"));
    let updated = records
        .update("b", "t", "rec /?#%", &patch, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(updated.fields.unwrap()["Owner"].is_null());
    let batch = BatchCreateRecordReqBody::new([row, patch.clone()]);
    let created = records
        .batch_create("b", "t", &batch, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(created.record_id_list.unwrap(), ["rec_a", "rec_b"]);
    let update = BatchUpdateRecordReqBody::new(
        [
            ("rec_a".into(), patch),
            (
                "rec_b".into(),
                RecordFields::from([("Calc".into(), json!("ignored").into())]),
            ),
        ]
        .into(),
    );
    let data = records
        .batch_update("b", "t", &update, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    let ignored = data.ignored_fields.unwrap();
    assert_eq!(ignored[0].id.as_deref(), Some("fld_calc"));
    assert_eq!(ignored[0].reason.as_deref(), Some("READONLY"));
    assert_eq!(ignored[0].extra["other"].as_bool(), Some(true));
    let empty = records
        .batch_update("b", "t", &update, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(empty.ignored_fields.is_none() && empty.extra.is_empty());
    let delete = BatchDeleteRecordReqBody::new(["rec_b", " rec_a "]);
    let data = records
        .batch_delete("b", "t", &delete, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.record_id_list.unwrap(), ["rec_b"]);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    for request in requests.iter() {
        check_app_id(request);
    }
    check(
        &requests[0],
        "POST /open-apis/base/v3/bases/b/tables/t/records",
        "tenant",
        Some(json!({"Name":"Alice"})),
    );
    check(
        &requests[1],
        "PATCH /open-apis/base/v3/bases/b/tables/t/records/rec%20%2F%3F%23%25",
        "user",
        Some(expected.clone()),
    );
    check(
        &requests[2],
        "POST /open-apis/base/v3/bases/b/tables/t/records/batch_create",
        "user",
        Some(json!({"create_records":[{"Name":"Alice"},expected]})),
    );
    for request in &requests[3..5] {
        check(
            request,
            "POST /open-apis/base/v3/bases/b/tables/t/records/batch_update",
            "tenant",
            Some(json!({"update_records":{"rec_a":expected,"rec_b":{"Calc":"ignored"}}})),
        );
    }
    check(
        &requests[5],
        "POST /open-apis/base/v3/bases/b/tables/t/records/batch_delete",
        "user",
        Some(json!({"record_id_list":["rec_b","rec_a"]})),
    );
    server.abort();
}

#[tokio::test]
async fn invalid_record_requests_fail_before_token_resolution() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let records = sdk.base_v3().record;
    let option = RequestOption::default();
    let bad = RecordFields::from([(" ".into(), json!("private-value").into())]);
    let row = fields();
    let ids: Vec<_> = (0..201).map(|i| format!("rec_{i}")).collect();
    let query = ListRecordHistoryQuery::new("b", "t", "r");
    for body in [
        BatchGetRecordReqBody::new([] as [&str; 0]),
        BatchGetRecordReqBody::new(["rec_a", " rec_a "]),
        BatchGetRecordReqBody::new([" "]),
        BatchGetRecordReqBody::new(&ids),
        BatchGetRecordReqBody::new(["r"]).select_fields([] as [&str; 0]),
        BatchGetRecordReqBody::new(["r"]).select_fields(["a", " a "]),
        BatchGetRecordReqBody::new(["r"]).select_fields([" "]),
        BatchGetRecordReqBody::new(["r"]).select_fields(&ids[..101]),
    ] {
        assert!(matches!(
            records.batch_get("b", "t", &body, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for bad_query in [
        query.page_size(0),
        query.page_size(51),
        query.max_version(0),
        query.max_version(-1),
        ListRecordHistoryQuery::new("b", "", "r"),
        ListRecordHistoryQuery::new("b", "t", "  "),
    ] {
        assert!(matches!(
            records.list_history(&bad_query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for body in [
        BatchDeleteRecordReqBody::new([" "]),
        BatchDeleteRecordReqBody::new(["rec_a", "rec_a "]),
        BatchDeleteRecordReqBody::new(&ids),
    ] {
        assert!(matches!(
            records.batch_delete("b", "t", &body, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for body in [
        BatchCreateRecordReqBody::new([]),
        BatchCreateRecordReqBody::new([row.clone(), bad.clone()]),
        BatchCreateRecordReqBody::new(vec![row.clone(); 201]),
    ] {
        assert!(matches!(
            records.batch_create("b", "t", &body, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for body in [
        BatchUpdateRecordReqBody::new(Default::default()),
        BatchUpdateRecordReqBody::new([(" ".into(), row.clone())].into()),
        BatchUpdateRecordReqBody::new([("r".into(), bad.clone())].into()),
        BatchUpdateRecordReqBody::new(ids.into_iter().map(|id| (id, row.clone())).collect()),
    ] {
        assert!(matches!(
            records.batch_update("b", "t", &body, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for error in [
        records.create("b", "t", &bad, &option).await.unwrap_err(),
        records.create("..", "t", &row, &option).await.unwrap_err(),
        records
            .update("b", "t", ".", &row, &option)
            .await
            .unwrap_err(),
        records
            .update("b", " ", "rec_a", &row, &option)
            .await
            .unwrap_err(),
    ] {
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
            records.create("b", "t", &row, &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            records.list_history(&query, &invalid).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn record_batches_accept_the_limits_in_one_request_each() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let records = sdk.base_v3().record;
    let ids: Vec<_> = (0..200).map(|i| format!("rec_{i}")).collect();
    let projection: Vec<_> = (0..100).map(|i| format!("fld_{i}")).collect();
    let get = BatchGetRecordReqBody::new(&ids).select_fields(&projection);
    let create = BatchCreateRecordReqBody::new(vec![fields(); 200]);
    let update =
        BatchUpdateRecordReqBody::new(ids.iter().map(|id| (id.clone(), fields())).collect());
    let delete = BatchDeleteRecordReqBody::new(&ids);
    let option = user();
    records.batch_get("b", "t", &get, &option).await.unwrap();
    records
        .batch_create("b", "t", &create, &option)
        .await
        .unwrap();
    records
        .batch_update("b", "t", &update, &option)
        .await
        .unwrap();
    records
        .batch_delete("b", "t", &delete, &option)
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    let bodies: Vec<Value> = requests
        .iter()
        .map(|r| serde_json::from_str(r.split_once("\r\n\r\n").unwrap().1).unwrap())
        .collect();
    assert_eq!(bodies[0]["select_fields"], json!(projection));
    assert_eq!(bodies[0]["record_id_list"], json!(ids));
    assert_eq!(bodies[1]["create_records"].as_array().unwrap().len(), 200);
    assert_eq!(bodies[2]["update_records"].as_object().unwrap().len(), 200);
    assert_eq!(bodies[3]["record_id_list"], json!(ids));
    server.abort();
}

#[tokio::test]
async fn all_record_writes_are_single_attempt_even_on_token_rejection_or_redirect() {
    for (status, headers, body) in [
        (429, "", ""),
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
        let records = sdk.base_v3().record;
        let option = RequestOption::default();
        let create = BatchCreateRecordReqBody::new([fields()]);
        let update = BatchUpdateRecordReqBody::new([("rec_a".into(), fields())].into());
        let delete = BatchDeleteRecordReqBody::new(["rec_a"]);
        for error in [
            records
                .create("b", "t", &fields(), &option)
                .await
                .unwrap_err(),
            records
                .update("b", "t", "rec_a", &fields(), &option)
                .await
                .unwrap_err(),
            records
                .batch_create("b", "t", &create, &option)
                .await
                .unwrap_err(),
            records
                .batch_update("b", "t", &update, &option)
                .await
                .unwrap_err(),
            records
                .batch_delete("b", "t", &delete, &option)
                .await
                .unwrap_err(),
        ] {
            assert!(!format!("{error:?}").contains("private-"));
            match status {
                429 => assert!(matches!(
                    error,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 429,
                        ..
                    })
                )),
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
        assert_eq!(requests.len(), 6);
        assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
        for request in &requests[1..] {
            assert!(request.contains("authorization: Bearer managed\r\n"));
            check_app_id(request);
        }
        server.abort();
    }
}

#[tokio::test]
async fn raw_and_typed_record_diagnostics_hide_ids_payloads_and_echoed_errors() {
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
        success(json!({"record_id":"private-created","fields":{"Name":"private-response"}})),
        success(json!({"data":"private-malformed"})),
        http_response_with_headers(
            429,
            "X-Request-Id: safe-id\r\n",
            r#"{"code":321,"msg":"private-gateway"}"#,
        ),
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
    let records = sdk.base_v3().record;
    let option = user();
    let row = RecordFields::from([("private-column".into(), json!("private-cell").into())]);
    let result = records
        .create("private-doc", "open-apis", &row, &option)
        .await
        .unwrap();
    assert_eq!(
        result.data.unwrap().record_id.as_deref(),
        Some("private-created")
    );
    let selection = BatchGetRecordReqBody::new(["private-id"]);
    let bad = records
        .batch_get("private-doc", "private-table", &selection, &option)
        .await
        .unwrap_err();
    assert!(matches!(bad, LarkError::Transport(_)));
    assert!(!format!("{bad:?}").contains("private-"));
    let err = records
        .update(
            "private-doc",
            "private-table",
            "private-record",
            &row,
            &option,
        )
        .await
        .unwrap_err();
    assert!(
        err.status() == Some(429) && err.log_id() == Some("safe-id") && err.api_code() == Some(321)
    );
    assert!(!format!("{err:?}").contains("private-"));
    let raw = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/open-apis"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let routes = [
        (
            Method::GET,
            "record_history?record_id=private-rec&table_id=private-table",
        ),
        (Method::POST, "tables/open-apis/records"),
        (Method::PATCH, "tables/private-table/records/private-rec"),
        (Method::POST, "tables/open-apis/records/./batch_get"),
        (
            Method::POST,
            "tables/private-table/records/%2e/batch_create",
        ),
        (Method::POST, "tables/private-table/records/batch_update/"),
        (Method::POST, "tables/private-table/records/batch_delete"),
    ];
    for (method, suffix) in &routes {
        let mut req = ApiReq::new(
            method.clone(),
            format!("/base/v3/bases/private-raw/{suffix}"),
        );
        if method != Method::GET {
            req.body = Some(ReqBody::json(&row).unwrap());
        }
        let error = raw
            .raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        assert!(!format!("{error:?}").contains("private-"));
        let LarkError::Api(error) = error else {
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
            3 + routes.len()
        );
        assert!(logs.contains("bases/:base_token/tables/:table_id/records/:record_id"));
        assert!(logs.contains("bases/:base_token/record_history"));
        assert!(logs.contains("bases/:base_token/tables/:table_id/records/batch_delete"));
        assert!(!logs.contains("private-"));
    }
    assert!(requests.lock().unwrap()[0].contains("private-cell"));
    // The older record endpoints keep their business error messages.
    for (method, suffix) in [
        (Method::GET, ""),
        (Method::POST, "/search"),
        (Method::POST, "/share_links/batch"),
    ] {
        let req = ApiReq::new(method, format!("/base/v3/bases/b/tables/t/records{suffix}"));
        let err = raw
            .raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::Api(err) if err.msg == "private-message"));
    }
    server.abort();
}
