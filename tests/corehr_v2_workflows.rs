mod common;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::service::common::PageQuery;
use larksuite_oapi_sdk_rs::service::corehr::v2::{
    AddOrRemoveApproverPreHireV2ReqBody, CorehrIdTypes, EditSeverancePayV2ReqBody, ObjectFieldData,
    QuerySeverancePayV2ReqBody, RevokeSeverancePayV2ReqBody, SeverancePayInfo,
    SubmitSeverancePayV2ReqBody,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::json;

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .max_attempts(3)
        .log_req_at_debug()
        .build()
        .unwrap()
}

fn tenant() -> RequestOption {
    RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    }
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("user".into()),
        ..Default::default()
    }
}

fn ids() -> CorehrIdTypes<'static> {
    let mut ids = CorehrIdTypes::default();
    ids.user_id_type = Some("open_id");
    ids.department_id_type = Some("department_id");
    ids
}

fn add_approver() -> AddOrRemoveApproverPreHireV2ReqBody {
    let mut body = AddOrRemoveApproverPreHireV2ReqBody::default();
    body.approve_type = Some("add_approver".into());
    body.task_id = Some("1".into());
    body.approver_employment_ids = vec!["private-id".into()];
    body.add_approver_reasons = vec!["private-reason".into()];
    body
}

fn submit() -> SubmitSeverancePayV2ReqBody {
    let mut info = SeverancePayInfo::default();
    info.severance_pay_amount = Some("123.4500".into());
    let mut body = SubmitSeverancePayV2ReqBody::default();
    body.employment_id = Some("private-id".into());
    body.severance_pay_info = Some(info);
    body
}

fn edit() -> EditSeverancePayV2ReqBody {
    let mut field = ObjectFieldData::default();
    field.field_name = Some("reason".into());
    field.value = Some("private-reason".into());
    let mut body = EditSeverancePayV2ReqBody::default();
    body.severance_pay_id = Some("private-pay".into());
    body.update_data = vec![field];
    body
}

fn revoke() -> RevokeSeverancePayV2ReqBody {
    let mut body = RevokeSeverancePayV2ReqBody::default();
    body.severance_pay_id = Some("private-pay".into());
    body.withdrawn_reason = Some("".into());
    body
}

#[tokio::test]
async fn onboarding_flow_and_approver_fields_keep_their_wire_names() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"flow_list":[{"id":"flow","name":{"zh_cn":"入职","en_us":"Onboard"}}]})),
        success(json!({"success":false})),
        success(json!({"success":true})),
    ])
    .await;
    let sdk = client(addr);
    let hr = sdk.corehr_v2();
    let page = PageQuery::new().page_size(10).page_token("a+/b");
    let data = hr
        .onboarding_flow
        .list(page, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        data.flow_list[0].name.as_ref().unwrap().zh_cn.as_deref(),
        Some("入职")
    );
    let mut body = add_approver();
    let response = hr
        .pre_hire
        .add_or_remove_approver("hire/1", &body, &tenant())
        .await
        .unwrap();
    assert_eq!(response.data.unwrap().success, Some(false));
    body.approve_type = Some("remove_approver".into());
    body.add_approver_reasons.clear();
    let response = hr
        .pre_hire
        .add_or_remove_approver("hire/1", &body, &tenant())
        .await
        .unwrap();
    assert_eq!(response.data.unwrap().success, Some(true));
    server.abort();
    let sent = requests.lock().unwrap();
    check(
        &sent[0],
        "GET /open-apis/corehr/v2/onboarding_flows?page_size=10&page_token=a%2B%2Fb",
        "tenant",
        None,
    );
    let path = "POST /open-apis/corehr/v2/pre_hires/hire%2F1/add_or_remove_approver";
    check(
        &sent[1],
        path,
        "tenant",
        Some(json!({"approve_type":"add_approver","task_id":"1",
        "approver_employment_ids":["private-id"],"add_approver_reasons":["private-reason"]})),
    );
    check(
        &sent[2],
        path,
        "tenant",
        Some(json!({"approve_type":"remove_approver","task_id":"1",
        "approver_employment_ids":["private-id"]})),
    );
}

#[tokio::test]
async fn department_metadata_and_probation_user_tokens_are_preserved() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"id":"dep"}],"total_count":0,"reject_export":false,"total":9})),
        success(json!({"items":[]})),
    ])
    .await;
    let sdk = client(addr);
    let hr = sdk.corehr_v2();
    let data = hr
        .department
        .search(json!({}), &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.total_count, Some(0));
    assert_eq!(data.reject_export, Some(false));
    assert_eq!(data.total, Some(9));
    hr.probation.search(json!({}), &user()).await.unwrap();
    hr.probation
        .search_by_query(
            json!({"employment_ids":["emp"]}),
            PageQuery::new().page_size(5),
            ids(),
            &tenant(),
        )
        .await
        .unwrap();
    server.abort();
    let sent = requests.lock().unwrap();
    check(
        &sent[0],
        "POST /open-apis/corehr/v2/departments/search",
        "tenant",
        Some(json!({})),
    );
    check(
        &sent[1],
        "POST /open-apis/corehr/v2/probation/search",
        "user",
        Some(json!({})),
    );
    check(
        &sent[2],
        "POST /open-apis/corehr/v2/probation/search?department_id_type=department_id&page_size=5&user_id_type=open_id",
        "tenant",
        Some(json!({"employment_ids":["emp"]})),
    );
}

#[tokio::test]
async fn severance_writes_keep_decimal_amounts_and_nested_edit_results() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"severance_pay_id":"private-pay","status":{"enum_name":"approving"},"created_time":"123"})),
        success(json!({"data":[{"field_name":"reason","value":"private-reason"}]})),
        http_response(200,r#"{"code":0,"msg":"ok"}"#),
    ]).await;
    let sdk = client(addr);
    let pay = sdk.corehr_v2().severance_pay;
    let submitted = pay.submit(&submit(), ids(), &tenant()).await.unwrap();
    assert!(!format!("{submitted:?} {:?}", submit()).contains("private"));
    let data = submitted.data.unwrap();
    assert_eq!(data.severance_pay_id.as_deref(), Some("private-pay"));
    assert_eq!(data.status.unwrap().enum_name.as_deref(), Some("approving"));
    let data = pay
        .edit(&edit(), Some("open_id"), &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.data[0].value.as_deref(), Some("private-reason"));
    assert!(
        pay.revoke(&revoke(), None, &tenant())
            .await
            .unwrap()
            .success()
    );
    server.abort();
    let sent = requests.lock().unwrap();
    check(
        &sent[0],
        "POST /open-apis/corehr/v2/severance_pays/submit?department_id_type=department_id&user_id_type=open_id",
        "tenant",
        Some(
            json!({"employment_id":"private-id","severance_pay_info":{"severance_pay_amount":"123.4500"}}),
        ),
    );
    check(
        &sent[1],
        "POST /open-apis/corehr/v2/severance_pays/edit?user_id_type=open_id",
        "tenant",
        Some(
            json!({"severance_pay_id":"private-pay","update_data":[{"field_name":"reason","value":"private-reason"}]}),
        ),
    );
    check(
        &sent[2],
        "POST /open-apis/corehr/v2/severance_pays/revoke",
        "tenant",
        Some(json!({"severance_pay_id":"private-pay","withdrawn_reason":""})),
    );
}

#[tokio::test]
async fn severance_query_preserves_filters_across_pages_and_honors_local_limits() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"total":"2","items":[]})),
        success(json!({"items":[{"severance_pay_id":"one","severance_pay_info":{"severance_pay_amount":"0.100"}}],"page_token":"next+","has_more":true})),
        success(json!({"items":[{"severance_pay_id":"two"}],"page_token":"extra","has_more":true})),
    ]).await;
    let sdk = client(addr);
    let pay = sdk.corehr_v2().severance_pay;
    let mut body = QuerySeverancePayV2ReqBody::default();
    body.statuses = vec!["approved".into()];
    let page = PageQuery::new().page_token("seed").page_size(1);
    let option = tenant();
    let result = pay.query(&body, page, ids(), &option).await.unwrap();
    assert_eq!(result.data.unwrap().total.as_deref(), Some("2"));
    let mut iter = pay.query_by_iterator(&body, page, ids(), &option).limit(2);
    let first = iter.next().await.unwrap().unwrap();
    assert_eq!(
        first
            .severance_pay_info
            .unwrap()
            .severance_pay_amount
            .as_deref(),
        Some("0.100")
    );
    assert_eq!(
        iter.next()
            .await
            .unwrap()
            .unwrap()
            .severance_pay_id
            .as_deref(),
        Some("two")
    );
    assert!(iter.next().await.unwrap().is_none());
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 3);
    for (req, token) in sent.iter().zip(["seed", "seed", "next%2B"]) {
        check(
            req,
            &format!(
                "POST /open-apis/corehr/v2/severance_pays/query?department_id_type=department_id&page_size=1&page_token={token}&user_id_type=open_id"
            ),
            "tenant",
            Some(json!({"statuses":["approved"]})),
        );
    }
}

#[tokio::test]
async fn invalid_credentials_ids_and_workflow_inputs_fail_before_dispatch() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let hr = sdk.corehr_v2();
    let mut change = add_approver();
    change.add_approver_reasons.clear();
    let mut invalid = revoke();
    invalid.operator_id = Some(" ".into());
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        http::HeaderValue::from_static("Bearer override"),
    );
    let page = PageQuery::new();
    let query = QuerySeverancePayV2ReqBody::default();
    for option in [
        RequestOption::default(),
        user(),
        RequestOption {
            tenant_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            headers: Some(headers),
            ..tenant()
        },
        RequestOption {
            file_download: true,
            ..tenant()
        },
    ] {
        for error in [
            hr.onboarding_flow.list(page, &option).await.unwrap_err(),
            hr.pre_hire
                .add_or_remove_approver("id", &add_approver(), &option)
                .await
                .unwrap_err(),
            hr.severance_pay
                .submit(&submit(), ids(), &option)
                .await
                .unwrap_err(),
            hr.severance_pay
                .query(&query, page, ids(), &option)
                .await
                .unwrap_err(),
            hr.severance_pay
                .edit(&edit(), None, &option)
                .await
                .unwrap_err(),
            hr.severance_pay
                .revoke(&revoke(), None, &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(error, LarkError::IllegalParam(_)));
        }
    }
    for error in [
        hr.pre_hire
            .add_or_remove_approver("..", &add_approver(), &tenant())
            .await
            .unwrap_err(),
        hr.pre_hire
            .add_or_remove_approver("id", &change, &tenant())
            .await
            .unwrap_err(),
        hr.severance_pay
            .revoke(&invalid, None, &tenant())
            .await
            .unwrap_err(),
        hr.severance_pay
            .query(&query, page.page_size(101), ids(), &tenant())
            .await
            .unwrap_err(),
        hr.severance_pay
            .submit(&Default::default(), ids(), &tenant())
            .await
            .unwrap_err(),
        hr.severance_pay
            .edit(&Default::default(), None, &tenant())
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(error, LarkError::IllegalParam(_)));
        assert!(!format!("{error:?}").contains("private"));
    }
    server.abort();
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn typed_and_raw_writes_never_replay_after_redirect_timeout_or_token_rejection() {
    for response in [
        http_response(504, "{}"),
        http_response_with_headers(307, "Location: /redirect\r\n", ""),
        http_response(
            200,
            r#"{"code":99991663,"msg":"private-echo","data":"wrong-type"}"#,
        ),
    ] {
        let rejected = response.contains("99991663");
        let (addr, server, requests) = mock_server_with_requests(vec![response]).await;
        let sdk = client(addr);
        let hr = sdk.corehr_v2();
        let mut errors = vec![
            hr.pre_hire
                .add_or_remove_approver("id", &add_approver(), &tenant())
                .await
                .unwrap_err(),
            hr.severance_pay
                .submit(&submit(), ids(), &tenant())
                .await
                .unwrap_err(),
            hr.severance_pay
                .edit(&edit(), None, &tenant())
                .await
                .unwrap_err(),
            hr.severance_pay
                .revoke(&revoke(), None, &tenant())
                .await
                .unwrap_err(),
        ];
        for suffix in [
            "pre_hires/id/add_or_remove_approver",
            "severance_pays/submit",
            "severance_pays/edit",
            "severance_pays/revoke",
        ] {
            let mut req = ApiReq::new(
                http::Method::POST,
                format!("/gateway/open-apis/corehr/v2/tmp/%2e%2e/{suffix}"),
            );
            req.supported_access_token_types = vec![AccessTokenType::Tenant];
            req.body = Some(ReqBody::json(&json!({"private":"private"})).unwrap());
            errors.push(
                sdk.raw_request_typed::<serde_json::Value>(&req, &tenant())
                    .await
                    .unwrap_err(),
            );
            let raw = sdk.raw_request(&req, &tenant()).await;
            if rejected {
                assert!(String::from_utf8_lossy(&raw.unwrap().raw_body).contains("private-echo"));
            } else {
                assert!(raw.is_err());
            }
        }
        for error in errors {
            if rejected {
                assert!(matches!(&error, LarkError::Api(e) if e.code == 99991663));
            }
            assert!(!format!("{error} {error:?}").contains("private"));
        }
        server.abort();
        assert_eq!(requests.lock().unwrap().len(), 12);
    }
}

#[tokio::test]
async fn diagnostics_keep_codes_and_request_ids_without_sensitive_hr_data() {
    use std::sync::Mutex;
    use tracing_subscriber::fmt::MakeWriter;
    use tracing_subscriber::fmt::writer::MakeWriterExt;

    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let test_thread = std::thread::current().id();
    tracing::subscriber::set_global_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(
                (|| LOGS.make_writer())
                    .with_filter(move |_| std::thread::current().id() == test_thread),
            )
            .finish(),
    )
    .unwrap();
    let denied = http_response_with_headers(
        403,
        "X-Request-Id: safe-id\r\nContent-Type: application/json\r\n",
        r#"{"code":123,"msg":"private-echo","data":"private-data"}"#,
    );
    let (addr, server, _) = mock_server_with_requests(vec![denied]).await;
    let sdk = client(addr);
    let hr = sdk.corehr_v2();
    let page = PageQuery::new().page_token("private-token");
    for error in [
        hr.onboarding_flow.list(page, &tenant()).await.unwrap_err(),
        hr.pre_hire
            .add_or_remove_approver("private-id", &add_approver(), &tenant())
            .await
            .unwrap_err(),
        hr.severance_pay
            .query(&Default::default(), page, ids(), &tenant())
            .await
            .unwrap_err(),
        hr.severance_pay
            .submit(&submit(), ids(), &tenant())
            .await
            .unwrap_err(),
        hr.severance_pay
            .edit(&edit(), None, &tenant())
            .await
            .unwrap_err(),
        hr.severance_pay
            .revoke(&revoke(), None, &tenant())
            .await
            .unwrap_err(),
        hr.department
            .search(json!({"private":true}), &tenant())
            .await
            .unwrap_err(),
        hr.probation
            .search(json!({"private":true}), &user())
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(&error, LarkError::Api(e) if e.code == 123));
        assert!(error.to_string().contains("safe-id"));
        assert!(!format!("{error} {error:?}").contains("private"));
    }
    server.abort();
    let logs = String::from_utf8(LOGS.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("/open-apis/corehr/v2/pre_hires/:pre_hire_id/add_or_remove_approver"));
    assert!(!logs.contains("private"), "{logs}");
}

#[tokio::test]
async fn severance_iterator_stops_on_empty_pages_and_repeated_cursors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[],"has_more":true,"page_token":"next"})),
        success(
            json!({"items":[{"severance_pay_id":"duplicate"}],"has_more":true,"page_token":"seed"}),
        ),
    ])
    .await;
    let sdk = client(addr);
    let pay = sdk.corehr_v2().severance_pay;
    let option = tenant();
    let filters = QuerySeverancePayV2ReqBody::default();
    let mut empty = pay.query_by_iterator(&filters, PageQuery::new(), ids(), &option);
    assert!(empty.next().await.unwrap().is_none());
    assert!(empty.next().await.unwrap().is_none());
    let mut stalled = pay.query_by_iterator(
        &filters,
        PageQuery::new().page_token("seed"),
        ids(),
        &option,
    );
    assert!(stalled.next().await.is_err());
    assert!(stalled.next().await.unwrap().is_none());
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 2);
}
