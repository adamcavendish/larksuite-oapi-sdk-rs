mod common;

use std::sync::Mutex;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_binary_responses,
    mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::service::acs::GetUserFaceQuery;
use larksuite_oapi_sdk_rs::service::admin::AiUsageLogQuery;
use larksuite_oapi_sdk_rs::service::attendance::{
    QueryRecordReqBody, QueryUserStatsDataReqBody, QueryUserStatsViewReqBody, QueryUserTaskQuery,
    QueryUserTaskReqBody, UpdateUserStatsViewReqBody,
};
use larksuite_oapi_sdk_rs::service::common::DownloadResp;
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, FormDataBuilder, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::json;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::writer::MakeWriterExt;

fn client_for(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("test_app_id", "test_secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap()
}

#[tokio::test]
async fn document_ai_recognition_sends_a_multipart_file() {
    let body = r#"{"code":0,"msg":"ok","data":{}}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    let response = client_for(addr)
        .document_ai()
        .ai
        .recognize_bank_card(
            FormDataBuilder::new()
                .file(
                    "file",
                    "bank-card.png",
                    b"bank-card-bytes".to_vec(),
                    Some("image/png"),
                )
                .build(),
            &RequestOption {
                tenant_access_token: Some("tenant-contract-token".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

    assert!(response.success());
    let request = requests.lock().unwrap().join("\n").to_ascii_lowercase();
    assert!(request.contains("post /open-apis/document_ai/v1/bank_card/recognize"));
    assert!(request.contains("content-type: multipart/form-data; boundary="));
    assert!(request.contains("name=\"file\""));
    assert!(request.contains("bank-card-bytes"));
    assert!(request.contains("authorization: bearer tenant-contract-token"));
}

#[tokio::test]
async fn calendar_event_subscription_accepts_a_tenant_token() {
    let body = r#"{"code":0,"msg":"ok"}"#;
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response(200, body)]).await;

    client_for(addr)
        .calendar()
        .event
        .subscription(
            "calendar-1",
            &RequestOption {
                tenant_access_token: Some("tenant-contract-token".to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

    let request = requests.lock().unwrap().join("\n").to_ascii_lowercase();
    assert!(
        request.contains("post /open-apis/calendar/v4/calendars/calendar-1/events/subscription")
    );
    assert!(request.contains("authorization: bearer tenant-contract-token"));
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

async fn tenant_downloads(
    client: &LarkClient,
    id: &str,
    option: &RequestOption,
) -> [Result<DownloadResp, LarkError>; 4] {
    [
        client
            .acs()
            .access_record_access_photo
            .download(id, option)
            .await,
        client
            .acs()
            .user_face
            .download_by_query(&GetUserFaceQuery::new(id), option)
            .await,
        client.corehr().file.download(id, option).await,
        client
            .corehr_v2()
            .signature_file
            .download_file(id, option)
            .await,
    ]
}

#[tokio::test]
async fn file_downloads_preserve_bytes_credentials_and_request_shapes() {
    let bytes = b"\xff\xd8\x00\x80\r\n\xff\xd9";
    let mut response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"result.bin\"\r\nContent-Length: {}\r\n\r\n",
        bytes.len()
    ).into_bytes();
    response.extend_from_slice(bytes);
    let (addr, server, requests) = mock_server_with_binary_responses(vec![response]).await;
    let client = client_for(addr);
    let mut files = Vec::from(tenant_downloads(&client, "文/%", &tenant()).await);
    let face = GetUserFaceQuery::new("ou_1")
        .is_cropped(false)
        .user_id_type("open_id");
    files.push(
        client
            .acs()
            .user_face
            .download_by_query(&face, &tenant())
            .await,
    );
    for option in [user(), tenant()] {
        files.push(client.vc().export.download_file("a+/b==", &option).await);
    }
    for file in files {
        let file = file.unwrap();
        assert_eq!(file.file_name.as_deref(), Some("result.bin"));
        assert_eq!(file.data, bytes);
        assert_eq!(file.api_resp.raw_body, bytes);
    }

    let expected = [
        (
            "GET /open-apis/acs/v1/access_records/%E6%96%87%2F%25/access_photo",
            "tenant",
        ),
        ("GET /open-apis/acs/v1/users/%E6%96%87%2F%25/face", "tenant"),
        ("GET /open-apis/corehr/v1/files/%E6%96%87%2F%25", "tenant"),
        (
            "POST /open-apis/corehr/v2/signature_files/%E6%96%87%2F%25/download",
            "tenant",
        ),
        (
            "GET /open-apis/acs/v1/users/ou_1/face?is_cropped=false&user_id_type=open_id",
            "tenant",
        ),
        (
            "GET /open-apis/vc/v1/exports/download?file_token=a%2B%2Fb%3D%3D",
            "user",
        ),
        (
            "GET /open-apis/vc/v1/exports/download?file_token=a%2B%2Fb%3D%3D",
            "tenant",
        ),
    ];
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), expected.len());
    for (request, (target, token)) in requests.iter().zip(expected) {
        check(request, target, token, None);
    }
    server.abort();
}

#[tokio::test]
async fn download_credentials_and_ids_are_checked_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response(200, "")]).await;
    let client = client_for(addr);
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    for option in [
        RequestOption::default(),
        RequestOption {
            tenant_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            headers: Some(headers),
            ..tenant()
        },
    ] {
        for result in tenant_downloads(&client, "private-id", &option).await {
            assert!(matches!(result, Err(LarkError::IllegalParam(_))));
        }
        assert!(matches!(
            client
                .vc()
                .export
                .download_file("private-token", &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for option in [
        user(),
        RequestOption {
            user_access_token: Some("user".into()),
            ..tenant()
        },
    ] {
        for result in tenant_downloads(&client, "private-id", &option).await {
            assert!(matches!(result, Err(LarkError::IllegalParam(_))));
        }
    }
    for id in ["", " ", ".", ".."] {
        for result in tenant_downloads(&client, id, &tenant()).await {
            assert!(matches!(result, Err(LarkError::IllegalParam(_))));
        }
    }
    assert!(matches!(
        client.vc().export.download_file(" ", &user()).await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn download_errors_keep_diagnostic_ids_and_redact_typed_and_raw_requests() {
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(|| LOGS.make_writer())
            .finish(),
    );
    let error = r#"{"code":123,"msg":"private-echo","error":{"log_id":"body-id"}}"#;
    let forbidden = http_response_with_headers(403, "X-Request-Id: request-id\r\n", error);
    let mut responses = vec![forbidden.clone(); 5];
    responses.extend([
        http_response(200, error),
        http_response_with_headers(206, "X-Tt-Logid: partial-id\r\n", "private-partial"),
        http_response_with_headers(200, "Content-Type: image/jpeg\r\nContent-Disposition: attachment; filename=private-photo.jpg\r\n", "private-bytes"),
    ]);
    responses.extend(vec![forbidden; 5]);
    responses.push(http_response(200, r#"{"code":123,"msg":"neighbor"}"#));
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let check_error = |err: LarkError, id: &str| {
        assert!(!format!("{err} {err:?}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected platform error")
        };
        assert_eq!(e.code, 123);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some(id));
    };
    let option = RequestOption {
        file_download: true,
        ..tenant()
    };
    for result in tenant_downloads(&client, "private-id", &option).await {
        check_error(result.unwrap_err(), "request-id");
    }
    let vc = client.vc().export;
    check_error(
        vc.download_file("private-token", &user())
            .await
            .unwrap_err(),
        "request-id",
    );
    check_error(
        vc.download_file("private-token", &user())
            .await
            .unwrap_err(),
        "body-id",
    );
    let partial = client
        .corehr()
        .file
        .download("private-id", &tenant())
        .await
        .unwrap_err();
    assert!(matches!(partial, LarkError::Transport(_)));
    assert!(partial.to_string().contains("partial-id"));
    assert!(!format!("{partial:?} {partial}").contains("private-"));
    let photo = client
        .acs()
        .access_record_access_photo
        .download("private-id", &tenant())
        .await
        .unwrap();
    assert_eq!(photo.data, b"private-bytes");
    for (method, path) in [
        (
            http::Method::GET,
            "vc/v1/exports/download?file_token=private-token",
        ),
        (
            http::Method::GET,
            "acs/v1/access_records/./private-id/access_photo/",
        ),
        (
            http::Method::GET,
            "acs/v1/users/private-id/%2e%2e/open-apis/face?x=private-value",
        ),
        (http::Method::GET, "corehr/v1/files/private-id"),
        (
            http::Method::POST,
            "corehr/v2/signature_files/private-id/download",
        ),
    ] {
        let raw = ApiReq::new(method, format!("/gateway/open-apis/{path}"));
        let err = client
            .raw_request_typed_with_token::<serde_json::Value>(
                raw,
                AccessTokenType::Tenant,
                &tenant(),
            )
            .await
            .unwrap_err();
        check_error(err, "request-id");
    }
    drop(guard);
    let err = vc.get("task", &tenant()).await.unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.msg == "neighbor"));
    assert_eq!(requests.lock().unwrap().len(), 14);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    for path in [
        "vc/v1/exports/download",
        "acs/v1/users/:user_id/face",
        "acs/v1/access_records/:access_record_id/access_photo",
        "corehr/v1/files/:id",
        "corehr/v2/signature_files/:signature_file_id/download",
    ] {
        assert!(logs.contains(path), "missing template for {path}");
    }
    assert!(!logs.contains("private-"));
    server.abort();
}

fn attendance_body() -> QueryUserTaskReqBody {
    QueryUserTaskReqBody {
        user_ids: Some(vec!["u1".into(), "u2".into(), "u3".into()]),
        check_date_from: Some(20261220),
        check_date_to: Some(20261221),
        need_overtime_result: Some(true),
    }
}

#[tokio::test]
async fn attendance_task_query_accepts_user_credentials() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let body = attendance_body();
    let data = client
        .attendance()
        .user_task
        .query(&body, "employee_id", &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(data.user_task_results.is_empty());
    check(
        &requests.lock().unwrap()[0],
        "POST /open-apis/attendance/v1/user_tasks/query?employee_type=employee_id",
        "user",
        Some(json!(body)),
    );
    server.abort();
}

#[tokio::test]
async fn attendance_preserves_partial_results_and_shifts_sharing_a_punch() {
    let data = json!({
        "user_task_results":[{"user_id":"private-user","day":20261220,"records":[
            {"check_in_record_id":"shared","task_shift_type":0},
            {"check_in_record_id":"shared","task_shift_type":1}
        ]}],
        "invalid_user_ids":["private-invalid"], "unauthorized_user_ids":["private-denied"]
    });
    let (addr, server, requests) = mock_server_with_requests(vec![success(data)]).await;
    let client = client_for(addr);
    let attendance = client.attendance();
    let body = attendance_body();
    let query = QueryUserTaskQuery::new(&body, "employee_no")
        .ignore_invalid_users(true)
        .include_terminated_user(false);
    let tasks = attendance
        .user_task
        .query_by_query(&query, &tenant())
        .await
        .unwrap();
    let legacy_body = QueryRecordReqBody {
        user_ids: body.user_ids.clone(),
        check_date_from: body.check_date_from,
        check_date_to: body.check_date_to,
        need_overtime_result: body.need_overtime_result,
        ..Default::default()
    };
    let records = attendance
        .record
        .query(&legacy_body, "employee_no", &user())
        .await
        .unwrap();
    assert!(!format!("{tasks:?} {records:?}").contains("private-"));
    let tasks = tasks.data.unwrap();
    let records = records.data.unwrap();
    assert!(records.user_datas.is_empty());
    assert_eq!(tasks.invalid_user_ids, ["private-invalid"]);
    assert_eq!(tasks.unauthorized_user_ids, ["private-denied"]);
    assert_eq!(records.invalid_user_ids, tasks.invalid_user_ids);
    assert_eq!(records.unauthorized_user_ids, tasks.unauthorized_user_ids);
    assert_eq!(
        json!(records.user_task_results),
        json!(tasks.user_task_results)
    );
    let shifts = &tasks.user_task_results[0].records;
    assert_eq!(shifts.len(), 2);
    assert_eq!(shifts[0].task_shift_type, Some(0));
    assert_eq!(shifts[1].task_shift_type, Some(1));
    assert!(
        shifts
            .iter()
            .all(|s| s.check_in_record_id.as_deref() == Some("shared"))
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let expected = json!({"user_ids":["u1","u2","u3"],"check_date_from":20261220,"check_date_to":20261221,"need_overtime_result":true});
    check(
        &requests[0],
        "POST /open-apis/attendance/v1/user_tasks/query?employee_type=employee_no&ignore_invalid_users=true&include_terminated_user=false",
        "tenant",
        Some(expected.clone()),
    );
    check(
        &requests[1],
        "POST /open-apis/attendance/v1/user_tasks/query?employee_type=employee_no",
        "user",
        Some(expected),
    );
    server.abort();
}

#[tokio::test]
async fn attendance_rejects_invalid_inputs_before_io_and_redacts_platform_errors() {
    let rejected = http_response_with_headers(
        403,
        "X-Request-Id: safe-id\r\nContent-Type: application/json\r\n",
        r#"{"code":12345,"msg":"private-echo","data":"private-body"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![rejected]).await;
    let client = client_for(addr);
    let tasks = client.attendance().user_task;
    for body in [
        QueryUserTaskReqBody {
            user_ids: None,
            ..attendance_body()
        },
        QueryUserTaskReqBody {
            user_ids: Some(vec![" ".into()]),
            ..attendance_body()
        },
        QueryUserTaskReqBody {
            user_ids: Some(vec!["u".into(); 51]),
            ..attendance_body()
        },
        QueryUserTaskReqBody {
            check_date_from: None,
            ..attendance_body()
        },
        QueryUserTaskReqBody {
            check_date_to: Some(20261219),
            ..attendance_body()
        },
        QueryUserTaskReqBody {
            check_date_from: Some(20260229),
            ..attendance_body()
        },
        QueryUserTaskReqBody {
            check_date_to: Some(20261301),
            ..attendance_body()
        },
    ] {
        assert!(matches!(
            tasks.query(&body, "employee_id", &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let body = attendance_body();
    for (kind, option) in [
        (" ", user()),
        ("employee_id", RequestOption::default()),
        (
            "employee_id",
            RequestOption {
                file_download: true,
                ..user()
            },
        ),
    ] {
        assert!(matches!(
            tasks.query(&body, kind, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    let body = QueryUserTaskReqBody {
        user_ids: Some((0..50).map(|i| format!("u{i}")).collect()),
        need_overtime_result: Some(false),
        ..body
    };
    let query = QueryUserTaskQuery::new(&body, "employee_id")
        .ignore_invalid_users(false)
        .include_terminated_user(true);
    let err = tasks.query_by_query(&query, &user()).await.unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    let LarkError::Api(error) = err else {
        panic!("expected platform rejection")
    };
    assert_eq!(error.code, 12345);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    check(
        &requests.lock().unwrap()[0],
        "POST /open-apis/attendance/v1/user_tasks/query?employee_type=employee_id&ignore_invalid_users=false&include_terminated_user=true",
        "user",
        Some(json!(body)),
    );
    server.abort();
}

const DELETE_REPORT: &str = "/open-apis/attendance/v1/archive_rule/del_report";

fn report_rows() -> serde_json::Value {
    json!({"month":"202612","operator_id":"private-manager","archive_rule_id":"private-rule","user_ids":["private-employee"]})
}

fn check_report_error(error: LarkError, code: i64) {
    assert!(!format!("{error:?} {error}").contains("private-"));
    let LarkError::Api(error) = error else {
        panic!("expected platform rejection")
    };
    assert_eq!(error.code, code);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
}

fn report_request() -> ApiReq {
    let mut req = ApiReq::new(http::Method::POST, DELETE_REPORT);
    req.supported_access_token_types = vec![AccessTokenType::Tenant];
    req.query_params.set("employee_type", "employee_no");
    req.body = Some(ReqBody::json(&report_rows()).unwrap());
    req
}

#[tokio::test]
async fn attendance_report_deletion_never_replays_across_typed_and_raw_requests() {
    for (status, response) in [
        (504, http_response(504, "{}")),
        (
            307,
            http_response_with_headers(307, "Location: /other\r\n", ""),
        ),
        (
            200,
            http_response(200, r#"{"code":99991663,"msg":"expired"}"#),
        ),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![response]).await;
        let api = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .max_attempts(3)
            .build()
            .unwrap();
        let req = report_request();
        let typed = api
            .attendance()
            .archive_rule
            .del_report(&report_rows(), &tenant())
            .await
            .unwrap_err();
        let decoded = api
            .raw_request_typed::<serde_json::Value>(&req, &tenant())
            .await
            .unwrap_err();
        let raw = api.raw_request(&req, &tenant()).await;
        server.abort();
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 3, "status {status}");
        check(
            &sent[0],
            &format!("POST {DELETE_REPORT}"),
            "tenant",
            Some(report_rows()),
        );
        for request in &sent[1..] {
            check(
                request,
                &format!("POST {DELETE_REPORT}?employee_type=employee_no"),
                "tenant",
                Some(report_rows()),
            );
        }
        if status == 200 {
            for error in [typed, decoded] {
                assert!(matches!(error, LarkError::Api(err) if err.code == 99991663));
            }
            assert!(
                String::from_utf8(raw.unwrap().raw_body)
                    .unwrap()
                    .contains("expired")
            );
        } else {
            assert!(raw.is_err());
        }
    }
}

#[tokio::test]
async fn attendance_report_stats_support_both_identities_and_encode_view_ids() {
    let stats = success(
        json!({"user_datas":[{"user_id":"employee","datas":[{"code":"days","value":"5"}]}],"invalid_user_list":["unavailable"]}),
    );
    let view = success(
        json!({"view":{"view_id":"v/7","user_id":"manager","items":[{"code":"days","title":"Days"}]}}),
    );
    for (option, token) in [(user(), "user"), (tenant(), "tenant")] {
        let (addr, server, requests) =
            mock_server_with_requests(vec![stats.clone(), view.clone(), view.clone()]).await;
        let api = client_for(addr);
        let attendance = api.attendance();
        let body = QueryUserStatsDataReqBody {
            user_id: Some("manager".into()),
            user_ids: Some(vec!["employee".into()]),
            need_history: Some(false),
            current_group_only: Some(false),
            ..Default::default()
        };
        let result = attendance
            .user_stats_data
            .query(&body, "employee_no", &option)
            .await
            .unwrap()
            .data
            .unwrap();
        assert_eq!(result.invalid_user_list, ["unavailable"]);
        assert_eq!(result.user_datas[0].datas[0].value.as_deref(), Some("5"));
        let query = QueryUserStatsViewReqBody {
            user_id: Some("manager".into()),
            ..Default::default()
        };
        let current = attendance
            .user_stats_view
            .query(&query, "employee_no", &option)
            .await
            .unwrap()
            .data
            .unwrap()
            .view
            .unwrap();
        assert_eq!(current.items[0].title.as_deref(), Some("Days"));
        let update = UpdateUserStatsViewReqBody {
            view: Some(current),
        };
        let updated = attendance
            .user_stats_view
            .update("v/7?#%", &update, "employee_no", &option)
            .await
            .unwrap();
        assert_eq!(
            updated.data.unwrap().view.unwrap().view_id.as_deref(),
            Some("v/7")
        );
        server.abort();
        let sent = requests.lock().unwrap();
        assert_eq!(sent.len(), 3);
        check(
            &sent[0],
            "POST /open-apis/attendance/v1/user_stats_datas/query?employee_type=employee_no",
            token,
            Some(
                json!({"user_id":"manager","user_ids":["employee"],"need_history":false,"current_group_only":false}),
            ),
        );
        check(
            &sent[1],
            "POST /open-apis/attendance/v1/user_stats_views/query?employee_type=employee_no",
            token,
            Some(json!({"user_id":"manager"})),
        );
        check(
            &sent[2],
            "PUT /open-apis/attendance/v1/user_stats_views/v%2F7%3F%23%25?employee_type=employee_no",
            token,
            Some(
                json!({"view":{"user_id":"manager","view_id":"v/7","items":[{"code":"days","title":"Days","child_items":[]}]}}),
            ),
        );
    }
}

#[tokio::test]
async fn attendance_report_employee_type_is_optional_and_only_in_the_url() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0}"#),
        success(json!({})),
        success(json!(null)),
    ])
    .await;
    let api = client_for(addr);
    let rules = api.attendance().archive_rule;
    let body = report_rows();
    assert!(rules.del_report(&body, &tenant()).await.unwrap().success());
    for kind in ["employee_id", "employee_no"] {
        let response = rules
            .del_report_with_employee_type(&body, kind, &tenant())
            .await
            .unwrap();
        assert!(response.success());
    }
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 3);
    for (request, suffix) in sent.iter().zip([
        "",
        "?employee_type=employee_id",
        "?employee_type=employee_no",
    ]) {
        check(
            request,
            &format!("POST {DELETE_REPORT}{suffix}"),
            "tenant",
            Some(report_rows()),
        );
    }
}

#[tokio::test]
async fn attendance_report_deletion_uses_managed_tenant_once_even_on_token_rejection() {
    let token = http_response(
        200,
        r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
    );
    let rejected = http_response_with_headers(
        401,
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        r#"{"code":99991663,"msg":"private-echo"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![token, rejected]).await;
    let api = LarkClient::builder("report-app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let rules = api.attendance().archive_rule;
    for option in [
        user(),
        RequestOption {
            user_access_token: Some("user".into()),
            ..tenant()
        },
    ] {
        assert!(matches!(
            rules.del_report(&report_rows(), &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    let error = rules
        .del_report_with_employee_type(&report_rows(), "employee_no", &RequestOption::default())
        .await
        .unwrap_err();
    server.abort();
    check_report_error(error, 99991663);
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert!(sent[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    check(
        &sent[1],
        &format!("POST {DELETE_REPORT}?employee_type=employee_no"),
        "managed",
        Some(report_rows()),
    );
}

#[tokio::test]
async fn attendance_report_rejects_invalid_identity_and_parameters_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let api = client_for(addr);
    let mut headers = http::HeaderMap::new();
    headers.insert(
        "authorization",
        http::HeaderValue::from_static("Bearer override"),
    );
    let overridden = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    for (client, option) in [
        (&api, RequestOption::default()),
        (
            &api,
            RequestOption {
                tenant_access_token: Some(" ".into()),
                ..Default::default()
            },
        ),
        (
            &api,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..Default::default()
            },
        ),
        (
            &api,
            RequestOption {
                file_download: true,
                ..tenant()
            },
        ),
        (
            &api,
            RequestOption {
                headers: Some(headers),
                ..tenant()
            },
        ),
        (&overridden, tenant()),
    ] {
        let a = client.attendance();
        for error in [
            a.archive_rule
                .del_report(&report_rows(), &option)
                .await
                .unwrap_err(),
            a.user_stats_data
                .query(&Default::default(), "employee_id", &option)
                .await
                .unwrap_err(),
            a.user_stats_view
                .query(&Default::default(), "employee_id", &option)
                .await
                .unwrap_err(),
            a.user_stats_view
                .update("id", &Default::default(), "employee_id", &option)
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(error, LarkError::IllegalParam(_)));
        }
    }
    let a = api.attendance();
    for id in [" ", ".", ".."] {
        assert!(matches!(
            a.user_stats_view
                .update(id, &Default::default(), "employee_no", &tenant())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for kind in [" ", "unknown"] {
        assert!(matches!(
            a.archive_rule
                .del_report_with_employee_type(&report_rows(), kind, &tenant())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(
        a.user_stats_view
            .query(&Default::default(), " ", &user())
            .await
            .is_err()
    );
    assert!(
        a.user_stats_data
            .query(&Default::default(), " ", &tenant())
            .await
            .is_err()
    );
    assert!(
        a.user_stats_view
            .update("view", &Default::default(), " ", &user())
            .await
            .is_err()
    );
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn attendance_report_diagnostics_preserve_codes_and_ids_without_employee_data() {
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
    let rejected = http_response_with_headers(
        403,
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        r#"{"code":123,"msg":"private-echo","data":"private-data"}"#,
    );
    let mut responses = vec![rejected; 8];
    responses.push(success(json!({"view":{"user_id":"private-manager"}})));
    responses.push(http_response(200, r#"{"code":456,"msg":"neighbor"}"#));
    let (addr, server, _) = mock_server_with_requests(responses).await;
    let api = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let a = api.attendance();
    let data = QueryUserStatsDataReqBody {
        user_id: Some("private-manager".into()),
        ..Default::default()
    };
    let view = QueryUserStatsViewReqBody {
        user_id: Some("private-manager".into()),
        ..Default::default()
    };
    let mut errors = vec![
        a.archive_rule
            .del_report(&report_rows(), &tenant())
            .await
            .unwrap_err(),
        a.user_stats_data
            .query(&data, "employee_id", &user())
            .await
            .unwrap_err(),
        a.user_stats_view
            .query(&view, "employee_id", &user())
            .await
            .unwrap_err(),
        a.user_stats_view
            .update(
                "private-view",
                &Default::default(),
                "employee_no",
                &tenant(),
            )
            .await
            .unwrap_err(),
    ];
    for (method, path) in [
        (http::Method::POST, "archive_rule/del_report"),
        (http::Method::POST, "user_stats_datas/query"),
        (http::Method::POST, "user_stats_views/query"),
        (http::Method::PUT, "user_stats_views/private-view"),
    ] {
        let mut req = report_request();
        req.http_method = method;
        req.api_path = format!("/gateway/extra/../open-apis/attendance/v1/ignored/%2e%2e/{path}");
        errors.push(
            api.raw_request_typed::<serde_json::Value>(&req, &tenant())
                .await
                .unwrap_err(),
        );
    }
    for err in errors {
        check_report_error(err, 123);
    }
    let response = a
        .user_stats_view
        .query(&view, "employee_no", &tenant())
        .await
        .unwrap();
    assert!(!format!("{response:?} {view:?} {data:?}").contains("private-"));
    assert_eq!(
        response.data.unwrap().view.unwrap().user_id.as_deref(),
        Some("private-manager")
    );
    let mut req = report_request();
    req.api_path.push_str("/other");
    req.body = None;
    let error = api
        .raw_request_typed::<serde_json::Value>(&req, &tenant())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("neighbor"));
    server.abort();
    let logs = String::from_utf8(LOGS.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("attendance/v1/user_stats_views/:user_stats_view_id"));
    assert!(!logs.contains("private-"), "{logs}");
}

#[tokio::test]
async fn ai_usage_keeps_body_pagination_and_fractional_quota() {
    let log = json!({
        "id":"private-id","entity_type":91,"entity_id":"private-entity","department_id":"private-dept",
        "time":1781529947123_i64,"scenario_translate":"private-detail",
        "scenarios":[{"biz_type":"group","biz1_type":"sub","biz2_type":"leaf"}],
        "feature_key":99,"usage_type":1,"used_quota":0.125,
        "notes":{"key_name":"label","key_type":3,"value":"private-note"},
        "descriptions":[{"value":"private-desc"}]
    });
    let cursor = "private-+/= &";
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[log],"page_token":cursor,"has_more":true})),
        success(json!({"items":[],"has_more":false})),
    ])
    .await;
    let api = client_for(addr);
    let logs = api.admin().ai_usage_log;
    let query = AiUsageLogQuery::new(1781529947, 1781529947);
    let first = logs.query_list(&query, &tenant()).await.unwrap();
    assert!(!format!("{first:?} {:?}", first.data).contains("private-"));
    let page = first.data.unwrap();
    assert_eq!(page.has_more, Some(true));
    let item = page.items.unwrap().pop().unwrap();
    assert_eq!(item.time, Some(1781529947123));
    assert_eq!(item.used_quota, Some(0.125));
    assert_eq!(
        item.scenarios.unwrap()[0].biz2_type.as_deref(),
        Some("leaf")
    );
    assert_eq!(item.notes.unwrap().value.as_deref(), Some("private-note"));
    assert_eq!(
        item.descriptions.unwrap()[0].value.as_deref(),
        Some("private-desc")
    );
    let query = query
        .page_token(page.page_token.unwrap())
        .page_size(500)
        .locale("ja-JP");
    assert!(!format!("{query:?}").contains("private-"));
    let last = logs
        .query_list(&query, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(last.has_more, Some(false));
    assert!(last.items.unwrap().is_empty());
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    let path = "POST /open-apis/admin/v1/ai_usage_log/query_list";
    check(
        &sent[0],
        path,
        "tenant",
        Some(json!({"date_start":1781529947,"date_end":1781529947})),
    );
    check(
        &sent[1],
        path,
        "tenant",
        Some(
            json!({"date_start":1781529947,"date_end":1781529947,"page_size":500,"locale":"ja-JP","page_token":cursor}),
        ),
    );
}

#[tokio::test]
async fn ai_usage_rejects_bad_options_before_io_and_sanitizes_typed_and_raw_errors() {
    let denied = http_response_with_headers(
        403,
        "X-Request-Id: safe-id\r\nContent-Type: application/json\r\n",
        r#"{"code":123,"msg":"private-echo","data":"private-wrong-type"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![denied]).await;
    let api = client_for(addr);
    let logs = api.admin().ai_usage_log;
    let q = AiUsageLogQuery::new(1, 2);
    for bad in [
        AiUsageLogQuery::new(2, 1),
        AiUsageLogQuery::new(-1, 2),
        q.clone().page_size(0),
        q.clone().page_size(501),
        q.clone().locale("private-locale"),
    ] {
        let err = logs.query_list(&bad, &tenant()).await.unwrap_err();
        assert!(matches!(err, LarkError::IllegalParam(_)));
        assert!(!format!("{err:?}").contains("private-"));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert(
        "authorization",
        http::HeaderValue::from_static("Bearer override"),
    );
    let other = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    assert!(
        other
            .admin()
            .ai_usage_log
            .query_list(&q, &tenant())
            .await
            .is_err()
    );
    for option in [
        user(),
        RequestOption::default(),
        RequestOption {
            tenant_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            file_download: true,
            ..tenant()
        },
        RequestOption {
            headers: Some(headers),
            ..tenant()
        },
    ] {
        assert!(matches!(
            logs.query_list(&q, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    let mut req = ApiReq::new(
        http::Method::POST,
        "/gateway/x/../open-apis/admin/v1/tmp/%2e%2e/ai_usage_log/query_list",
    );
    req.supported_access_token_types = vec![AccessTokenType::Tenant];
    req.body = Some(ReqBody::json(&json!({"page_token":"private-token"})).unwrap());
    for error in [
        logs.query_list(&q.page_token("private-token"), &tenant())
            .await
            .unwrap_err(),
        api.raw_request_typed::<serde_json::Value>(&req, &tenant())
            .await
            .unwrap_err(),
    ] {
        check_report_error(error, 123);
    }
    server.abort();
    assert_eq!(requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn verification_reads_accept_user_and_tenant_identities() {
    use larksuite_oapi_sdk_rs::service::verification::GetVerificationQuery;
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({})); 4]).await;
    let client = client_for(addr);
    let api = client.verification().verification;
    for option in [user(), tenant()] {
        api.get(&option).await.unwrap();
        api.get_by_query(&GetVerificationQuery::new(), &option)
            .await
            .unwrap();
    }
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 4);
    for (req, token) in sent.iter().zip(["user", "user", "tenant", "tenant"]) {
        check(
            req,
            "GET /open-apis/verification/v1/verification",
            token,
            None,
        );
    }
}

#[tokio::test]
async fn compensation_lists_preserve_identity_and_pagination() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"items":[]})); 8]).await;
    let client = client_for(addr);
    let api = client.compensation();
    for option in [user(), tenant()] {
        api.change_reason
            .list(Some(10), Some("next"), &option)
            .await
            .unwrap();
        api.indicator
            .list(Some(10), Some("next"), &option)
            .await
            .unwrap();
        api.item
            .list(Some(10), Some("next"), &option)
            .await
            .unwrap();
        api.plan
            .list(Some(10), Some("next"), &option)
            .await
            .unwrap();
    }
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 8);
    for (page, token) in sent.as_chunks::<4>().0.iter().zip(["user", "tenant"]) {
        for (req, path) in page
            .iter()
            .zip(["change_reasons", "indicators", "items", "plans"])
        {
            check(
                req,
                &format!("GET /open-apis/compensation/v1/{path}?page_size=10&page_token=next"),
                token,
                None,
            );
        }
    }
}
