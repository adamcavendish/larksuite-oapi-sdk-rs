mod common;

use std::net::SocketAddr;
use std::sync::Mutex;

use common::{http_response, http_response_with_headers, mock_server_with_requests};
use larksuite_oapi_sdk_rs::service::approval::{
    ApprovalNodeUsers, CreateInstanceReqBody, InitiateInstanceReqBody,
    SearchLaunchableApprovalsQuery,
};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::{Value, json};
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
        user_access_token: Some("approval-user".into()),
        ..Default::default()
    }
}

fn assert_user_request<'a>(request: &'a str, target: &str) -> &'a str {
    let (headers, body) = request.split_once("\r\n\r\n").unwrap();
    assert_eq!(
        headers.lines().next().unwrap(),
        format!("{target} HTTP/1.1")
    );
    assert!(headers.contains("authorization: Bearer approval-user"));
    body
}

#[tokio::test]
async fn search_paginates_in_the_body_and_preserves_external_links() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0,"data":{"approvals":[
            {"approval_code":"a1","approval_name":"请假","description":"年假","is_external":false},
            {"approval_code":"a2","is_external":true,"create_link":"https://example.org/create?id=2"},
            {"approval_code":"a3"}
        ],"has_more":true,"page_token":"opaque+/= ?#"}}"#),
        http_response(200, r#"{"code":0,"data":{"approvals":[],"has_more":false,"page_token":"end"}}"#),
    ]).await;
    let client = client_for(addr);
    let definitions = client.approval().approval;
    let query = SearchLaunchableApprovalsQuery::new()
        .keyword("请假")
        .locale("zh-CN")
        .page(PageQuery::new().page_size(20));

    let response = definitions
        .search_launchable(&query, &user())
        .await
        .unwrap();
    assert!(response.success());
    let first = response.data.unwrap();
    let items = first.approvals.as_deref().unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].approval_code.as_deref(), Some("a1"));
    assert_eq!(items[0].approval_name.as_deref(), Some("请假"));
    assert_eq!(items[0].description.as_deref(), Some("年假"));
    assert_eq!(items[0].is_external, Some(false));
    assert_eq!(items[1].is_external, Some(true));
    assert_eq!(
        items[1].create_link.as_deref(),
        Some("https://example.org/create?id=2")
    );
    assert_eq!(items[2].is_external, None);
    assert_eq!(first.next_page_token(), Some("opaque+/= ?#"));

    let query = query.page(query.page.page_token(first.next_page_token()));
    let last = definitions
        .search_launchable(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(last.approvals.as_deref().unwrap().is_empty());
    assert_eq!(last.page_token.as_deref(), Some("end"));
    assert_eq!(last.next_page_token(), None);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for (request, cursor) in requests.iter().zip([None, first.next_page_token()]) {
        let mut expected = json!({"keyword":"请假","locale":"zh-CN","page_size":20});
        if let Some(token) = cursor {
            expected["page_token"] = json!(token);
        }
        let body = assert_user_request(
            request,
            "POST /open-apis/approval/v4/approvals/search_launchable",
        );
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), expected);
    }
    server.abort();
}

#[tokio::test]
async fn empty_search_omits_unset_fields_and_requires_both_pagination_signals() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0,"data":{"has_more":true}}"#),
        http_response(
            200,
            r#"{"code":0,"data":{"has_more":true,"page_token":""}}"#,
        ),
        http_response(200, r#"{"code":0,"data":{"page_token":"unused"}}"#),
    ])
    .await;
    let client = client_for(addr);
    for _ in 0..3 {
        let page = client
            .approval()
            .approval
            .search_launchable(&SearchLaunchableApprovalsQuery::new(), &user())
            .await
            .unwrap()
            .data
            .unwrap();
        assert_eq!(page.next_page_token(), None);
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in requests.iter() {
        let body = assert_user_request(
            request,
            "POST /open-apis/approval/v4/approvals/search_launchable",
        );
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), json!({}));
    }
    server.abort();
}

#[tokio::test]
async fn detail_preserves_the_form_snapshot_and_approver_constraints() {
    let form = r#"[{ "id":"widget-1", "type":"input", "required":true }]"#;
    let body = json!({"code":0,"data":{
        "approval_name":"Leave",
        "form":form,
        "node_list":[
            {"name":"Manager","node_id":"n1","custom_node_id":"manager","node_type":"AND",
             "need_approver":true,"approver_chosen_multi":false,"require_signature":true,
             "approver_chosen_range":[{"approver_range_type":0},
                 {"approver_range_type":2,"approver_range_ids":["ou_1","ou_2"]}]},
            {"node_id":"n2","node_type":"CC_NODE","need_approver":false},
            {"node_id":"n3","node_type":"FUTURE"}
        ]
    }});
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, &body.to_string()),
        http_response(200, r#"{"code":0,"data":{"approval_name":"Minimal"}}"#),
    ])
    .await;
    let client = client_for(addr);
    let definitions = client.approval().approval;
    let detail = definitions
        .get_detail("apv /?#%", Some("en-US"), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(detail.approval_name.as_deref(), Some("Leave"));
    assert_eq!(detail.form.as_deref(), Some(form));
    let nodes = detail.node_list.unwrap();
    assert_eq!(nodes[0].name.as_deref(), Some("Manager"));
    assert_eq!(nodes[0].node_id.as_deref(), Some("n1"));
    assert_eq!(nodes[0].custom_node_id.as_deref(), Some("manager"));
    assert_eq!(nodes[0].need_approver, Some(true));
    assert_eq!(nodes[0].approver_chosen_multi, Some(false));
    assert_eq!(nodes[0].require_signature, Some(true));
    let ranges = nodes[0].approver_chosen_range.as_deref().unwrap();
    assert_eq!(ranges[0].approver_range_type, Some(0));
    assert!(ranges[0].approver_range_ids.is_none());
    assert_eq!(ranges[1].approver_range_type, Some(2));
    assert_eq!(
        ranges[1].approver_range_ids.as_deref().unwrap(),
        ["ou_1", "ou_2"]
    );
    assert_eq!(nodes[1].node_type.as_deref(), Some("CC_NODE"));
    assert_eq!(nodes[1].custom_node_id, None);
    assert_eq!(nodes[2].node_type.as_deref(), Some("FUTURE"));

    let minimal = definitions
        .get_detail("a2", None, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(minimal.form.is_none());
    assert!(minimal.node_list.is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        assert_user_request(
            &requests[0],
            "GET /open-apis/approval/v4/approvals/apv%20%2F%3F%23%25/detail?locale=en-US"
        ),
        ""
    );
    assert_eq!(
        assert_user_request(
            &requests[1],
            "GET /open-apis/approval/v4/approvals/a2/detail"
        ),
        ""
    );
    server.abort();
}

#[tokio::test]
async fn user_approvals_reject_invalid_options_before_sending() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0}"#)]).await;
    let client = client_for(addr);
    let definitions = client.approval().approval;
    let query = SearchLaunchableApprovalsQuery::new();
    let mut headers = http::HeaderMap::new();
    headers.insert("authorization", "Bearer other".parse().unwrap());
    for option in [
        RequestOption::default(),
        RequestOption {
            user_access_token: Some("  ".into()),
            ..Default::default()
        },
        RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..Default::default()
        },
        RequestOption {
            app_access_token: Some("app".into()),
            ..Default::default()
        },
        RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..user()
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
        assert!(matches!(
            definitions.search_launchable(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            definitions.get_detail("abc", None, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            client
                .approval()
                .instance
                .initiate(&InitiateInstanceReqBody::new("abc"), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let with_default = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers)
        .build()
        .unwrap();
    assert!(matches!(
        with_default
            .approval()
            .approval
            .get_detail("abc", None, &user())
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn detail_rejects_empty_and_dot_path_segments_before_sending() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0}"#)]).await;
    let client = client_for(addr);
    let definitions = client.approval().approval;
    for code in ["", " ", ".", ".."] {
        assert!(matches!(
            definitions.get_detail(code, None, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn business_errors_are_reported_before_decoding_success_data() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":1395001,"msg":"denied","data":"unexpected"}"#,
    )])
    .await;
    let client = client_for(addr);
    let definitions = client.approval().approval;
    let search = definitions
        .search_launchable(&SearchLaunchableApprovalsQuery::new(), &user())
        .await;
    let detail = definitions.get_detail("abc", None, &user()).await;
    for error in [search.unwrap_err(), detail.unwrap_err()] {
        let LarkError::Api(error) = error else {
            panic!("expected an API error, got {error:?}")
        };
        assert_eq!(error.code, 1395001);
        assert_eq!(error.msg, "denied");
    }
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn tenant_get_keeps_its_original_route_and_structured_form() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"data":{"approval_code":"a1","form":{"form":"tenant form"}}}"#,
    )])
    .await;
    let option = RequestOption {
        tenant_access_token: Some("approval-tenant".into()),
        ..Default::default()
    };
    let response = client_for(addr)
        .approval()
        .approval
        .get("a1", None, None, None, &option)
        .await
        .unwrap();
    assert_eq!(
        response.data.unwrap().form.unwrap().form.as_deref(),
        Some("tenant form")
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("GET /open-apis/approval/v4/approvals/a1 HTTP/1.1\r\n"));
    assert!(requests[0].contains("authorization: Bearer approval-tenant"));
    server.abort();
}

#[tokio::test]
async fn initiate_encodes_filled_controls_once_and_keeps_node_assignments() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"data":{"instance_code":"i1","instance_link":"https://example.org/i1"}}"#,
        ),
        http_response(200, r#"{"code":0,"data":{"instance_code":"i2"}}"#),
    ])
    .await;
    let client = client_for(addr);
    let instances = client.approval().instance;
    let controls = [
        json!({"id":"reason","type":"input","value":"出差\n\"上海\""}),
        json!({"id":"cost","type":"amount","value":125.5,"currency":"CNY"}),
        json!({"id":"rows","type":"fieldList","value":[[{"id":"c1","type":"number","value":2}]]}),
    ];
    let approvers = [ApprovalNodeUsers::new("manager", &["ou_a", "ou_b"])];
    let cc = [ApprovalNodeUsers::new("n2", &["ou_c"])];
    let body = InitiateInstanceReqBody::new("a1")
        .form(&controls)
        .unwrap()
        .node_approver_list(&approvers)
        .node_cc_list(&cc)
        .uuid("Unique-1");
    let data = instances
        .initiate(&body, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.instance_code.as_deref(), Some("i1"));
    assert_eq!(
        data.instance_link.as_deref(),
        Some("https://example.org/i1")
    );
    let minimal = instances
        .initiate(&InitiateInstanceReqBody::new("a2"), &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(minimal.instance_link, None);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let target = "POST /open-apis/approval/v4/instances/initiate";
    let full = assert_user_request(&requests[0], target);
    assert_eq!(
        serde_json::from_str::<Value>(full).unwrap(),
        json!({
            "approval_code":"a1",
            "form":serde_json::to_string(&controls).unwrap(),
            "node_approver_list":[{"key":"manager","value":["ou_a","ou_b"]}],
            "node_cc_list":[{"key":"n2","value":["ou_c"]}],
            "uuid":"Unique-1"
        })
    );
    let minimal = assert_user_request(&requests[1], target);
    assert_eq!(
        serde_json::from_str::<Value>(minimal).unwrap(),
        json!({"approval_code":"a2"})
    );
    server.abort();
}

#[tokio::test]
async fn initiate_keeps_submissions_and_instance_links_out_of_diagnostics() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let link = "https://example.org/private-instance";
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            &json!({"code":0,"data":{"instance_link":link}}).to_string(),
        ),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Tt-Logid: submit-id\r\n",
            r#"{"code":60012,"msg":"private-note","error":{"message":"private-attachment"}}"#,
        ),
        http_response(
            200,
            r#"{"code":0,"data":{"instance_link":{"private":"private-link"}}}"#,
        ),
        http_response(200, r#"{"code":0,"data":{"instance_code":"private-raw"}}"#),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let body = InitiateInstanceReqBody::new("private-code")
        .form(&[
            json!({"id":"reason","type":"input","value":"private-note"}),
            json!({"id":"file","type":"attachmentV2","value":["private-attachment"]}),
        ])
        .unwrap()
        .uuid("private-uuid");
    let instances = client.approval().instance;
    let result = instances.initiate(&body, &user()).await.unwrap();
    assert_eq!(result.data.unwrap().instance_link.as_deref(), Some(link));
    let duplicate = instances.initiate(&body, &user()).await.unwrap_err();
    let malformed = instances.initiate(&body, &user()).await.unwrap_err();

    let mut req = ApiReq::new(
        http::Method::POST,
        "/open-apis/approval/v4/instances/initiate?locale=en-US",
    );
    req.body = Some(ReqBody::json(&body).unwrap());
    let raw = client
        .raw_request_with_token(req, AccessTokenType::User, &user())
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&raw.raw_body).contains("private-raw"));

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(
        requests
            .iter()
            .all(|r| r.contains("private-note") && r.contains("private-attachment"))
    );
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    let url = format!("url=http://{addr}/open-apis/approval/v4/instances/initiate");
    assert!(
        logs.lines()
            .any(|line| line.contains(&url) && line.contains("lark.request method="))
    );
    assert!(
        logs.lines()
            .any(|line| line.contains(&url) && line.contains("lark.response status="))
    );
    assert!(
        !logs.contains("private-"),
        "approval payload appeared in tracing output"
    );
    assert!(!format!("{duplicate:?} {malformed:?}").contains("private-"));
    let LarkError::Api(error) = duplicate else {
        panic!("expected a duplicate UUID error")
    };
    assert_eq!(error.code, 60012);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("submit-id"));
    server.abort();
}

#[tokio::test]
async fn initiate_preserves_uuid_conflict_and_never_replays_a_submission() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
        http_response(200, r#"{"code":60012,"msg":"duplicate","data":"conflict"}"#),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let instances = client.approval().instance;
    let body = InitiateInstanceReqBody::new("a1");
    assert!(matches!(
        instances
            .initiate(&InitiateInstanceReqBody::new(" "), &user())
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(matches!(
        instances.initiate(&body.clone().uuid("A"), &user()).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    assert!(matches!(
        instances.initiate(&body, &user()).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. }
        ))
    ));
    assert!(
        matches!(instances.initiate(&body.uuid("a"), &user()).await, Err(LarkError::Api(err)) if err.code == 60012)
    );
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn tenant_instance_create_keeps_the_initiator_and_original_path() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":0,"data":{"instance_code":"tenant-1"}}"#,
    )])
    .await;
    let body = CreateInstanceReqBody {
        approval_code: Some("a1".into()),
        open_id: Some("ou_1".into()),
        ..Default::default()
    };
    let option = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let client = client_for(addr);
    client
        .approval()
        .instance
        .create(&body, Some("open_id"), &option)
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let (headers, body) = requests[0].split_once("\r\n\r\n").unwrap();
    assert!(
        headers
            .starts_with("POST /open-apis/approval/v4/instances?user_id_type=open_id HTTP/1.1\r\n")
    );
    assert!(headers.contains("authorization: Bearer tenant"));
    assert_eq!(
        serde_json::from_str::<Value>(body).unwrap(),
        json!({"approval_code":"a1","open_id":"ou_1"})
    );
    server.abort();
}
