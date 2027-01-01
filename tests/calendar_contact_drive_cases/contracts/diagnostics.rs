use std::sync::Mutex;

use larksuite_oapi_sdk_rs::service::drive::v2::QuotaDetails;
use larksuite_oapi_sdk_rs::{AccessTokenType, ApiReq, ReqBody};
use serde_json::Value;
use tracing_subscriber::fmt::MakeWriter;

use super::{
    ApplyPermissionMemberReqBody, CalendarEventSearchQuery, CommentElement,
    CreateFileCommentV2ReqBody, FileHistoryQuery, LarkClient, LarkError, ListSecureLabelsQuery,
    PageQuery, RequestedPermission, SearchUserQuery, UserProfilesQuery, json, tenant, user,
};
use crate::common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};

fn capture_logs(logs: &'static Mutex<Vec<u8>>) -> tracing::subscriber::DefaultGuard {
    tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || logs.make_writer())
            .finish(),
    )
}

#[tokio::test]
async fn private_bodies_and_path_values_stay_out_of_diagnostics() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"meta_data":{"app_link":"private-calendar"}}]})),
        success(json!({"share_link":"https://example.org/?token=private-share"})),
        success(json!({"user_profiles":[{"description":{"default_value":"private-description"}}]})),
        success(json!({"user_quota":{"id":"private-quota"}})),
        success(json!({})),
        success(json!({"comment_id":"private-comment"})),
        success(json!({"share_link":"private-raw"})),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = user();
    let events = client.calendar().event;
    events
        .search_event(
            &CalendarEventSearchQuery::new("private-calendar-id", "private-search"),
            &option,
        )
        .await
        .unwrap();
    events
        .share_info("private-calendar-id", "private-event-id", &option)
        .await
        .unwrap();
    client
        .contact()
        .user
        .batch_query_profiles(&UserProfilesQuery::new(&["private-user"]), &option)
        .await
        .unwrap();
    client
        .drive_v2()
        .quota_details()
        .get("private-user-id", &option)
        .await
        .unwrap();
    let drive = client.drive();
    drive
        .file
        .update_title("private-file-id", "docx", "private-title", &option)
        .await
        .unwrap();
    let elements = [CommentElement::Text {
        text: "private-text",
    }];
    let body = CreateFileCommentV2ReqBody::new("docx", &elements);
    drive
        .file_comment
        .create_v2("private-file-id", &body, &option)
        .await
        .unwrap();
    let raw = ApiReq::new(
        http::Method::POST,
        "/open-apis/calendar/v4/calendars/private-cal/events/private-evt/share_info/",
    );
    let response = client
        .raw_request_with_token(raw, AccessTokenType::User, &option)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&response.raw_body).contains("private-raw"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 7);
    for (index, marker) in [
        (0, "private-search"),
        (2, "private-user"),
        (4, "private-title"),
        (5, "private-text"),
        (6, "private-evt"),
    ] {
        assert!(requests[index].contains(marker));
    }
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    let url = format!("url=http://{addr}/open-apis/");
    for label in ["lark.request method=", "lark.response status="] {
        assert_eq!(
            logs.lines()
                .filter(|line| line.contains(label) && line.contains(&url))
                .count(),
            requests.len()
        );
    }
    for path in [
        "calendars/:calendar_id/events/search_event",
        "calendars/:calendar_id/events/:event_id/share_info",
        "files/:file_token",
        "files/:file_token/new_comments",
        "quota_details/:quota_detail_id",
    ] {
        assert!(logs.contains(path), "missing diagnostic template: {path}");
    }
    assert!(
        !logs.contains("private-"),
        "private data in HTTP debug logs"
    );
    server.abort();
}

#[tokio::test]
async fn raw_title_redaction_is_independent_of_the_base_url_boundary() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let rejected = http_response_with_headers(
        200,
        "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
        r#"{"code":123,"msg":"private-error"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![rejected]).await;
    for (base, path) in [
        ("", "/open-apis/drive/v1/files/private-doc?type=docx"),
        ("/open-apis", "/drive/v1/files/private-doc?type=docx"),
        ("/", "open-apis/drive/v1/files/private-doc?type=docx"),
    ] {
        let client = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}{base}"))
            .log_req_at_debug()
            .build()
            .unwrap();
        let mut patch = ApiReq::new(http::Method::PATCH, path);
        patch.body = Some(ReqBody::json(&json!({"new_title":"private-raw-title"})).unwrap());
        let err = client
            .raw_request_typed_with_token::<Value>(patch, AccessTokenType::User, &user())
            .await
            .unwrap_err();
        assert!(!format!("{err:?}").contains("private-"), "base {base:?}");
        let LarkError::Api(err) = err else {
            panic!("expected an API error")
        };
        assert_eq!(err.code, 123);
        assert_eq!(err.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in &*requests {
        check(
            request,
            "PATCH /open-apis/drive/v1/files/private-doc?type=docx",
            "user",
            Some(json!({"new_title":"private-raw-title"})),
        );
    }
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=PATCH").count(), 3);
    assert_eq!(logs.matches("lark.response status=200").count(), 3);
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn response_and_gateway_logs_hide_ids_even_without_body_logging() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"biz_infos":"private-malformed"})),
        http_response(429, ""),
        http_response(504, ""),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}/open-apis"))
        .max_attempts(1)
        .build()
        .unwrap();
    for status in [200, 429, 504] {
        let req = ApiReq::new(http::Method::GET, "/drive/v2/quota_details/private-id");
        let err = client
            .raw_request_typed_with_token::<QuotaDetails>(req, AccessTokenType::User, &user())
            .await
            .unwrap_err();
        assert!(!format!("{err:?}").contains("private-"));
        assert!(matches!(
            (status, err),
            (200, LarkError::Transport(_))
                | (
                    429,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 429,
                        ..
                    })
                )
                | (
                    504,
                    LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status {
                        status: 504,
                        ..
                    })
                )
        ));
    }
    assert_eq!(requests.lock().unwrap().len(), 3);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("lark.response status=200"));
    assert!(logs.contains("rate limited (429)"));
    assert!(logs.contains("server timeout (504)"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn scheduling_omits_private_payloads_and_preserves_error_codes_and_ids() {
    use larksuite_oapi_sdk_rs::service::calendar::{
        CheckRoomAvailabilityRequest, FindRoomsRequest, SuggestTimesRequest,
    };
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"ai_action_guidance":"private-guidance"})),
        http_response(
            200,
            r#"{"code":0,"data":{"available_rooms":"private-malformed"}}"#,
        ),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-request\r\n",
            r#"{"code":190014,"msg":"private-rejection","data":{"room_availabilitys":false}}"#,
        ),
        http_response(403, "private-http"),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let freebusy = client.calendar().freebusy;
    let start = "2026-12-21T08:00:00Z";
    let end = "2026-12-21T09:00:00Z";
    let query = SuggestTimesRequest::new(start, end).attendee_user_ids(&["private-user"]);
    let times = freebusy.suggest_times(&query, &user()).await.unwrap();
    assert_eq!(
        times.data.unwrap().ai_action_guidance.as_deref(),
        Some("private-guidance")
    );
    let malformed = freebusy
        .find_rooms(
            &FindRoomsRequest::new(start, end).building("private-building"),
            &tenant(),
        )
        .await
        .unwrap_err();
    let rejected = freebusy
        .check_room_availability(
            &CheckRoomAvailabilityRequest::new(
                "private-calendar",
                "private-event",
                start,
                end,
                &["private-room"],
            ),
            &user(),
        )
        .await
        .unwrap_err();
    let forbidden = freebusy.suggest_times(&query, &user()).await.unwrap_err();
    for error in [&malformed, &rejected, &forbidden] {
        assert!(!format!("{error:?}").contains("private-"));
    }
    assert!(matches!(malformed, LarkError::Transport(_)));
    assert!(matches!(forbidden, LarkError::Transport(_)));
    let LarkError::Api(error) = rejected else {
        panic!("expected the room check error");
    };
    assert_eq!(error.code, 190014);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-request"));
    assert_eq!(requests.lock().unwrap().len(), 4);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=POST").count(), 4);
    assert!(logs.contains("lark.response status=200"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn contact_search_redacts_queries_results_and_echoed_errors() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"meta_data":{"mail_address":"private-mail"}}],"notice":"private-notice"})),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":123,"msg":"private-echo","data":{"items":false}}"#,
        ),
        http_response(200, r#"{"code":0,"data":{"items":"private-invalid"}}"#),
        http_response(403, "private-denied"),
    ]).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let users = client.contact().user;
    let query = SearchUserQuery::new()
        .query("private-search")
        .user_ids(&["ou_private-id"]);
    let result = users.search(&query, &user()).await.unwrap();
    assert_eq!(
        result.data.unwrap().notice.as_deref(),
        Some("private-notice")
    );
    let rejected = users.search(&query, &user()).await.unwrap_err();
    assert!(!format!("{rejected:?}").contains("private-"));
    let LarkError::Api(error) = rejected else {
        panic!("expected a platform error")
    };
    assert_eq!(error.code, 123);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    for _ in 0..2 {
        let error = users.search(&query, &user()).await.unwrap_err();
        assert!(matches!(error, LarkError::Transport(_)));
        assert!(!format!("{error:?}").contains("private-"));
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[0].contains("private-search"));
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=POST").count(), 4);
    assert!(logs.contains("lark.response status=200"));
    assert!(logs.contains("/open-apis/contact/v3/users/search"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn file_history_and_downloads_hide_tokens_metadata_and_bytes() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let rejected = |code| {
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            &format!(r#"{{"code":{code},"msg":"private-error","data":"wrong shape"}}"#),
        )
    };
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"name":"private-doc","edit_user_id":"private-editor"}]})),
        http_response(200, r#"{"content":"private-file"}"#),
        rejected(123),
        rejected(99991663),
        http_response_with_headers(
            403,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":1061004,"msg":"private-denied"}"#,
        ),
        success(json!({"items":[{"name":"private-raw"}]})),
        http_response(200, r#"{"content":"private-raw"}"#),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let files = client.drive().file;
    let query = FileHistoryQuery::new("private-token").last_edit_time("1777013770000");
    files.history(&query, &user()).await.unwrap();
    let version = "7633658129540910621";
    files
        .download_version("private-token", version, &user())
        .await
        .unwrap();
    for (error, code) in [
        (files.history(&query, &user()).await.unwrap_err(), 123),
        (
            files
                .download_version("private-token", version, &user())
                .await
                .unwrap_err(),
            99991663,
        ),
        (
            files
                .download_version("private-token", version, &user())
                .await
                .unwrap_err(),
            1061004,
        ),
    ] {
        assert!(!format!("{error:?} {error}").contains("private-"));
        let LarkError::Api(error) = error else {
            panic!("expected a platform error")
        };
        assert_eq!(error.code, code);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    for path in [
        "/gateway/open-apis/drive/v1/files/private-raw/./history",
        "/gateway/open-apis/drive/v1/files/private-raw/extra/%2e%2e/download/",
    ] {
        let raw = ApiReq::new(http::Method::GET, path);
        let response = client
            .raw_request_with_token(raw, AccessTokenType::User, &user())
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&response.raw_body).contains("private-raw"));
    }
    assert_eq!(requests.lock().unwrap().len(), 7);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=GET").count(), 7);
    assert!(logs.contains("/open-apis/drive/v1/files/:file_token/history"));
    assert!(logs.contains("/open-apis/drive/v1/files/:file_token/download"));
    for marker in ["private-", version, "1777013770000"] {
        assert!(!logs.contains(marker));
    }
    server.abort();
}

#[tokio::test]
async fn version_writes_hide_tokens_and_versions_but_keep_diagnostic_ids() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let rejected = |status| {
        http_response_with_headers(
            status,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":1061004,"msg":"private-echo","data":"private-result"}"#,
        )
    };
    let (addr, server, requests) = mock_server_with_requests(vec![
        rejected(403),
        rejected(429),
        rejected(200),
        rejected(200),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let files = client.drive().file;
    let version = "7633658129540910621";
    let error = files
        .revert_version("private-file", version, &user())
        .await
        .unwrap_err();
    assert!(!format!("{error:?} {error}").contains("private-"));
    let LarkError::Api(error) = error else {
        panic!("expected a platform error")
    };
    assert_eq!(error.code, 1061004);
    assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));

    let error = files
        .delete_version("private-file", version, &tenant())
        .await
        .unwrap_err();
    assert!(!format!("{error:?} {error}").contains("private-"));
    assert!(
        error.status() == Some(429)
            && error.log_id() == Some("safe-id")
            && error.api_code() == Some(1061004)
    );

    for path in [
        "/gateway/open-apis/drive/v1/files/private-raw/./revert",
        "/gateway/open-apis/drive/v1/files/private-raw/extra/%2e%2e/version_del/",
    ] {
        let mut raw = ApiReq::new(http::Method::POST, path);
        raw.body = Some(ReqBody::json(&json!({"version":version})).unwrap());
        let error = client
            .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &user())
            .await
            .unwrap_err();
        assert!(!format!("{error:?} {error}").contains("private-"));
        assert!(matches!(error, LarkError::Api(e) if e.code == 1061004));
    }
    assert_eq!(requests.lock().unwrap().len(), 4);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=POST").count(), 4);
    assert!(logs.contains("/open-apis/drive/v1/files/:file_token/revert"));
    assert!(logs.contains("/open-apis/drive/v1/files/:file_token/version_del"));
    assert!(!logs.contains("private-"));
    assert!(!logs.contains(version));
    server.abort();
}

#[tokio::test]
async fn preview_diagnostics_hide_tokens_versions_reasons_and_downloads() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let rejected = |status| {
        http_response_with_headers(
            status,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            r#"{"code":1061004,"msg":"private-echo","data":"wrong shape"}"#,
        )
    };
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"preview_results":[{"preview_status":1,"reason":"private-reason"}]})),
        http_response_with_headers(200, "Content-Type: application/pdf\r\n", "private-bytes"),
        success(json!({"preview_results":[{"preview_type":{"id":"private-invalid"}}]})),
        rejected(403),
        rejected(200),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let media = client.drive().media;
    let version = "7633658129540910621";
    let option = user();
    media
        .preview_result("private-file", Some(version), &option)
        .await
        .unwrap();
    let download = media
        .preview_download("private-file", "0", Some(version), &option)
        .await
        .unwrap();
    assert_eq!(download.data, b"private-bytes");
    let malformed = media
        .preview_result("private-file", None, &option)
        .await
        .unwrap_err();
    assert!(matches!(malformed, LarkError::Transport(_)));
    assert!(!format!("{malformed:?} {malformed}").contains("private-"));
    let denied = media
        .preview_result("private-file", Some(version), &option)
        .await
        .unwrap_err();
    let mut errors = vec![denied];
    for path in [
        "/gateway/open-apis/drive/v1/medias/private-raw/./preview_result",
        "/gateway/open-apis/drive/v1/medias/private-raw/extra/%2e%2e/preview_result/",
    ] {
        let mut raw = ApiReq::new(http::Method::POST, path);
        raw.body = Some(ReqBody::json(&json!({"version":"private-version"})).unwrap());
        errors.push(
            client
                .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &option)
                .await
                .unwrap_err(),
        );
    }
    for error in errors {
        assert!(!format!("{error:?} {error}").contains("private-"));
        let LarkError::Api(error) = error else {
            panic!("expected a platform error")
        };
        assert_eq!(error.code, 1061004);
        assert_eq!(error.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    drop(guard);
    let other = ApiReq::new(http::Method::POST, "/open-apis/drive/v1/medias/file/other");
    let error = client
        .raw_request_typed_with_token::<Value>(other, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(e) if e.msg == "private-echo"));
    assert_eq!(requests.lock().unwrap().len(), 7);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=POST").count(), 5);
    assert!(logs.contains("/medias/:file_token/preview_result"));
    assert!(logs.contains("/medias/:file_token/preview_download"));
    assert!(!logs.contains("private-") && !logs.contains(version));
    server.abort();
}

#[tokio::test]
async fn secure_label_diagnostics_keep_approval_codes_and_hide_labels_and_targets() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let rejected = |status, code| {
        http_response_with_headers(
            status,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            &format!(r#"{{"code":{code},"msg":"private-echo","data":"private-data"}}"#),
        )
    };
    let id = "7217780879644737540";
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"id":id,"name":"private-name"}],"page_token":"private-next"})),
        rejected(403, 1063013),
        rejected(200, 1063002),
        rejected(429, 99991400),
        rejected(200, 1063002),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .max_attempts(3)
        .build()
        .unwrap();
    let labels = client.drive_v2().secure_labels();
    let query = ListSecureLabelsQuery::new()
        .lang("zh")
        .page(PageQuery::new().page_token("private-cursor"));
    let option = user();
    labels.list(&query, &option).await.unwrap();
    let approval = labels
        .update("private-doc", "docx", id, &option)
        .await
        .unwrap_err();
    let denied = labels.list(&query, &option).await.unwrap_err();
    for (error, code) in [(approval, 1063013), (denied, 1063002)] {
        assert!(!format!("{error} {error:?}").contains("private-"));
        let LarkError::Api(e) = error else {
            panic!("expected a platform error")
        };
        assert_eq!(e.code, code);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let limited = labels
        .update("private-doc", "file", id, &option)
        .await
        .unwrap_err();
    assert!(!format!("{limited} {limited:?}").contains("private-"));
    assert!(
        limited.status() == Some(429)
            && limited.api_code() == Some(99991400)
            && limited.log_id() == Some("safe-id")
    );
    let mut raw = ApiReq::new(
        http::Method::PATCH,
        "/gateway/open-apis/drive/v2/files/private-raw/extra/%2e%2e/secure_label/",
    );
    raw.body = Some(ReqBody::json(&json!({"id":id})).unwrap());
    for request in [
        raw,
        ApiReq::new(
            http::Method::GET,
            "/gateway/open-apis/drive/v2/./my_secure_labels",
        ),
    ] {
        let error = client
            .raw_request_typed_with_token::<Value>(request, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        assert!(!format!("{error} {error:?}").contains("private-"));
        assert!(matches!(error, LarkError::Api(e) if e.code == 1063002));
    }
    drop(guard);
    let other = ApiReq::new(http::Method::PATCH, "/open-apis/drive/v2/files/doc/other");
    let error = client
        .raw_request_typed_with_token::<Value>(other, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(e) if e.msg == "private-echo"));
    assert_eq!(requests.lock().unwrap().len(), 7);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=").count(), 6);
    assert!(logs.contains("/drive/v2/my_secure_labels"));
    assert!(logs.contains("/drive/v2/files/:file_token/secure_label"));
    assert!(!logs.contains("private-") && !logs.contains(id));
    server.abort();
}

#[tokio::test]
async fn permission_requests_keep_quota_and_refusal_codes_but_hide_tokens_and_notes() {
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let rejected = |status, code| {
        http_response_with_headers(
            status,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            &format!(r#"{{"code":{code},"msg":"private-echo","data":"private-invalid"}}"#),
        )
    };
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"applied":true,"note":"private-response"})),
        rejected(429, 1063006),
        rejected(400, 1063007),
        rejected(200, 1063007),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .max_attempts(3)
        .build()
        .unwrap();
    let members = client.drive().permission_member;
    let option = user();
    let body = ApplyPermissionMemberReqBody::new(RequestedPermission::Edit).remark("private-note");
    members
        .apply("private-file", "docx", &body, &option)
        .await
        .unwrap();
    let limited = members
        .apply("private-file", "docx", &body, &option)
        .await
        .unwrap_err();
    assert!(!format!("{limited} {limited:?}").contains("private-"));
    assert!(
        limited.status() == Some(429)
            && limited.api_code() == Some(1063006)
            && limited.log_id() == Some("safe-id")
    );
    for _ in 0..2 {
        let error = members
            .apply("private-file", "docx", &body, &option)
            .await
            .unwrap_err();
        assert!(!format!("{error} {error:?}").contains("private-"));
        let LarkError::Api(e) = error else {
            panic!("expected a platform error")
        };
        assert_eq!(e.code, 1063007);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    for path in [
        "/gateway/open-apis/drive/v1/permissions/private-raw/./members/apply",
        "/gateway/open-apis/drive/v1/permissions/private-raw/extra/%2e%2e/members/apply/",
    ] {
        let mut raw = ApiReq::new(http::Method::POST, path);
        raw.body = Some(ReqBody::json(&body).unwrap());
        let error = client
            .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        assert!(!format!("{error} {error:?}").contains("private-"));
        assert!(matches!(error, LarkError::Api(e) if e.code == 1063007));
    }
    drop(guard);
    let other = ApiReq::new(
        http::Method::POST,
        "/open-apis/drive/v1/permissions/doc/members",
    );
    let error = client
        .raw_request_typed_with_token::<Value>(other, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(e) if e.msg == "private-echo"));
    assert_eq!(requests.lock().unwrap().len(), 7);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert_eq!(logs.matches("lark.request method=POST").count(), 6);
    assert!(logs.contains("/drive/v1/permissions/:token/members/apply"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn drive_root_and_wiki_moves_hide_tokens_and_results_in_typed_and_raw_diagnostics() {
    use larksuite_oapi_sdk_rs::service::wiki::DriveDestination;
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let mut responses = vec![
        success(json!({"token":"private-root"})),
        success(json!({"task_id":"private-task"})),
        success(
            json!({"task":{"move_wiki_to_docs_result":{"status":0,"obj_token":"private-object","url":"private-link"}}}),
        ),
    ];
    responses.extend(std::iter::repeat_n(
        http_response_with_headers(
            403,
            "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
            r#"{"code":123,"msg":"private-echo","data":"private-body"}"#,
        ),
        6,
    ));
    responses.push(http_response(200, r#"{"code":17,"msg":"neighbor"}"#));
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = user();
    let wiki = client.wiki_v2();
    let meta = client.drive().meta;
    let root = || meta.root_folder(&option);
    let submit = || {
        wiki.node.move_to_drive(
            "private-node",
            DriveDestination::Folder("private-folder"),
            &option,
        )
    };
    let read = || wiki.task.get_move_to_drive("private-task", &option);
    root().await.unwrap();
    submit().await.unwrap();
    read().await.unwrap();
    let check_error = |err: LarkError| {
        assert!(!format!("{err} {err:?}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected platform error")
        };
        assert_eq!(e.code, 123);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    };
    check_error(root().await.unwrap_err());
    check_error(submit().await.unwrap_err());
    check_error(read().await.unwrap_err());
    for (method, route) in [
        (http::Method::GET, "drive/explorer/v2/./root_folder/meta"),
        (
            http::Method::POST,
            "wiki/v2/nodes/private-extra/%2e%2e/private-node/move_wiki_to_docs",
        ),
        (http::Method::GET, "wiki/v2/tasks/./private-task"),
    ] {
        let mut raw = ApiReq::new(
            method,
            format!("/gateway/open-apis/{route}/?x=private-query"),
        );
        if raw.http_method == http::Method::POST {
            raw.body = Some(ReqBody::json(&json!({"folder_token":"private-folder"})).unwrap());
        }
        check_error(
            client
                .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &option)
                .await
                .unwrap_err(),
        );
    }
    drop(guard);
    let neighbor = ApiReq::new(http::Method::GET, "/open-apis/wiki/v2/tasks/id/detail");
    let err = client
        .raw_request_typed_with_token::<Value>(neighbor, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(matches!(err,LarkError::Api(e) if e.msg=="neighbor"));
    assert_eq!(requests.lock().unwrap().len(), 10);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("/drive/explorer/v2/root_folder/meta"));
    assert!(logs.contains("/wiki/v2/nodes/:node_token/move_wiki_to_docs"));
    assert!(logs.contains("/wiki/v2/tasks/:task_id"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn event_diagnostics_hide_keys_attendees_and_meeting_notes_on_typed_and_raw_calls() {
    use larksuite_oapi_sdk_rs::service::calendar::{
        CreateEventQuery, CreateEventReqBody, EventAttachmentChange, EventWriteOptions,
        GetEventQuery, ListEventQuery, PatchEventQuery, PatchEventReqBody, ReplyEventReqBody,
        RsvpStatus,
    };
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let mut responses = vec![
        success(json!({"event":{"summary":"private-summary"}})),
        success(json!({"event":{"vchat":{"meeting_settings":{"password":"private-pin"}}}})),
        success(json!({"items":[{"attachments":[{"file_token":"private-file"}]}]})),
        success(json!({"instance_relation_infos":[{"meeting_notes":["private-note"]}]})),
        success(json!({"items":[{"description_rich":"private-rich"}]})),
        success(json!({"items":[{"self_rsvp_status":"private-rsvp"}],"page_token":"private-next"})),
    ];
    responses.extend(std::iter::repeat_n(
        http_response_with_headers(
            403,
            "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
            r#"{"code":123,"msg":"private-echo","data":"private-value"}"#,
        ),
        13,
    ));
    responses.push(http_response(200, r#"{"code":42,"msg":"neighbor"}"#));
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let events = client.calendar().event;
    let body = CreateEventReqBody {
        summary: Some("private-title".into()),
        ..Default::default()
    };
    let query = CreateEventQuery::new("private-calendar", &body).idempotency_key("private-key");
    events.create_by_query(&query, &user()).await.unwrap();
    events
        .get_by_query(
            &GetEventQuery::new("private-calendar", "private-event").need_meeting_settings(true),
            &user(),
        )
        .await
        .unwrap();
    events
        .list_by_query(
            &ListEventQuery::new("private-calendar").op_user_id("private-user"),
            &tenant(),
        )
        .await
        .unwrap();
    events
        .get_instance_relation("private-calendar", "private-id", &user())
        .await
        .unwrap();
    events
        .instance_view_range("private-calendar", 0, 100, Some("private-type"), &user())
        .await
        .unwrap();
    events
        .instances(
            "private-calendar",
            "private-series",
            Some("0"),
            Some("100"),
            None,
            Some("private-cursor"),
            &tenant(),
        )
        .await
        .unwrap();
    let check_error = |err: LarkError| {
        assert!(!format!("{err} {err:?}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected API error")
        };
        assert_eq!(e.code, 123);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    };
    check_error(events.create_by_query(&query, &user()).await.unwrap_err());
    let changes = [EventAttachmentChange::remove("private-token")];
    let body = PatchEventReqBody::default();
    let patch = PatchEventQuery::new("private-calendar", "private-event", &body).options(
        EventWriteOptions::new()
            .description_rich("private-description")
            .attachments(&changes),
    );
    check_error(events.patch_by_query(&patch, &tenant()).await.unwrap_err());
    check_error(
        events
            .delete("private-calendar", "private-event", None, &tenant())
            .await
            .unwrap_err(),
    );
    check_error(
        events
            .reply(
                "private-calendar",
                "private-event",
                &ReplyEventReqBody::new(RsvpStatus::Decline),
                &user(),
            )
            .await
            .unwrap_err(),
    );
    for (method, tail) in [
        (
            http::Method::DELETE,
            "private-calendar/events/private-event",
        ),
        (
            http::Method::POST,
            "private-calendar/events/private-event/reply",
        ),
        (http::Method::PATCH, "private-calendar/events/private-event"),
        (http::Method::POST, "private-calendar/events"),
        (http::Method::GET, "open-apis/events"),
        (http::Method::GET, "private-calendar/events/instance_view"),
        (
            http::Method::GET,
            "private-calendar/events/private-event/instances",
        ),
        (http::Method::GET, "private-calendar/events/private-event"),
        (
            http::Method::POST,
            "private-calendar/events/mget_instance_relation_info",
        ),
    ] {
        let mut raw = ApiReq::new(
            method,
            format!(
                "/gateway/open-apis/calendar/v4/calendars/./private-extra/%2e%2e/{tail}/?q=private-query"
            ),
        );
        if matches!(raw.http_method, http::Method::POST | http::Method::PATCH) {
            raw.body = Some(ReqBody::json(&json!({"text":"private-body"})).unwrap());
        }
        check_error(
            client
                .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &user())
                .await
                .unwrap_err(),
        );
    }
    drop(guard);
    let neighbor = ApiReq::new(
        http::Method::GET,
        "/open-apis/calendar/v4/calendars/cal/events/evt/instances/other",
    );
    let err = client
        .raw_request_typed_with_token::<Value>(neighbor, AccessTokenType::User, &user())
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.msg == "neighbor"));
    assert_eq!(requests.lock().unwrap().len(), 20);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("calendars/:calendar_id/events/:event_id"));
    assert!(logs.contains("calendars/:calendar_id/events/mget_instance_relation_info"));
    assert!(logs.contains("calendars/:calendar_id/events/instance_view"));
    assert!(logs.contains("calendars/:calendar_id/events/:event_id/instances"));
    assert!(logs.contains("calendars/:calendar_id/events/:event_id/reply"));
    assert!(!logs.contains("decline"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn attendee_routes_hide_invitee_data_and_echoes_in_typed_and_raw_diagnostics() {
    use larksuite_oapi_sdk_rs::service::calendar::{
        AttendeeIdentity, CreateAttendeeReqBody, DeleteAttendeeQuery, DeleteAttendeeReqBody,
        EventAttendee, ListAttendeeQuery,
    };
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let mut responses = vec![
        success(json!({"attendees":[{"attendee_id":"private-att"}]})),
        success(json!({})),
        success(json!({"items":[{"resource_customization":[{"input_content":"private-form"}]}]})),
        success(json!({"items":[{"open_id":"private-member"}]})),
    ];
    responses.extend(std::iter::repeat_n(
        http_response_with_headers(
            403,
            "X-Tt-Logid: safe-id\r\n",
            r#"{"code":123,"msg":"private-echo","data":"private-value"}"#,
        ),
        4,
    ));
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let calendar = client.calendar();
    let ids = [AttendeeIdentity::ThirdParty {
        third_party_email: "private-guest@example.org",
    }];
    let body = CreateAttendeeReqBody {
        attendees: Some(vec![EventAttendee::new(ids[0])]),
        ..Default::default()
    };
    calendar
        .attendee
        .create("private-cal", "private-event", &body, None, &user())
        .await
        .unwrap();
    calendar
        .attendee
        .delete_by_query(
            &DeleteAttendeeQuery::new(
                "private-cal",
                "private-event",
                &DeleteAttendeeReqBody::default(),
            )
            .delete_ids(&ids),
            &user(),
        )
        .await
        .unwrap();
    calendar
        .attendee
        .list_by_query(
            &ListAttendeeQuery::new("private-cal", "private-event").op_user_id("private-user"),
            &tenant(),
        )
        .await
        .unwrap();
    calendar
        .attendee_chat_member
        .list(
            "private-cal",
            "private-event",
            "private-att",
            None,
            None,
            None,
            &user(),
        )
        .await
        .unwrap();
    for (method, tail) in [
        (http::Method::POST, ""),
        (http::Method::GET, ""),
        (http::Method::POST, "/batch_delete"),
        (http::Method::GET, "/private-att/chat_members"),
    ] {
        let mut raw = ApiReq::new(
            method,
            format!(
                "/gateway/open-apis/calendar/v4/calendars/private-cal/events/private-event/attendees{tail}/?q=private-query"
            ),
        );
        if raw.http_method == http::Method::POST {
            raw.body = Some(ReqBody::json(&json!({"text":"private-body"})).unwrap());
        }
        let err = client
            .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &user())
            .await
            .unwrap_err();
        assert!(!format!("{err} {err:?}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected API error")
        };
        assert_eq!(e.code, 123);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    drop(guard);
    assert_eq!(requests.lock().unwrap().len(), 8);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("attendees/:attendee_id/chat_members"));
    assert!(logs.contains("attendees/batch_delete"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn wiki_delete_and_move_diagnostics_mask_ids_bodies_and_echoed_messages() {
    use larksuite_oapi_sdk_rs::service::wiki::{
        DeleteChildren, DeleteNodeQuery, MoveDocsToWikiReqBody,
    };
    static LOGS: Mutex<Vec<u8>> = Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let failed = http_response_with_headers(
        403,
        "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
        r#"{"code":131011,"msg":"private-echo","data":"private-payload"}"#,
    );
    let mut replies = vec![failed; 6];
    replies.push(success(json!({"task_id":"private-result"})));
    replies.push(success(json!({"task_id":{"bad":"private-value"}})));
    replies.push(http_response(200, r#"{"code":17,"msg":"neighbor"}"#));
    let (addr, server, requests) = mock_server_with_requests(replies).await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = user();
    let wiki = client.wiki_v2();
    let query = DeleteNodeQuery::new("private-space", "private-node", DeleteChildren::Promote);
    let body = MoveDocsToWikiReqBody {
        obj_type: Some("docx".into()),
        obj_token: Some("private-document".into()),
        ..Default::default()
    };
    let check_error = |err: LarkError| {
        assert!(!format!("{err} {err:?}").contains("private-"));
        let LarkError::Api(err) = err else {
            panic!("missing platform error")
        };
        assert_eq!(err.code, 131011);
        assert_eq!(err.error.unwrap().log_id.as_deref(), Some("safe-id"));
    };
    check_error(
        wiki.node
            .delete_with_options(&query, &option)
            .await
            .unwrap_err(),
    );
    check_error(
        wiki.space
            .delete("private-space", &option)
            .await
            .unwrap_err(),
    );
    check_error(
        wiki.node
            .move_docs_to_wiki("private-space", &body, &option)
            .await
            .unwrap_err(),
    );
    for (method, path) in [
        (http::Method::DELETE, "./private-space"),
        (
            http::Method::DELETE,
            "private-space/nodes/private-old/%2e%2e/private-node",
        ),
        (
            http::Method::POST,
            "private-space/nodes/./move_docs_to_wiki",
        ),
    ] {
        let mut req = ApiReq::new(
            method,
            format!("/gateway/open-apis/wiki/v2/spaces/{path}/?id=private-query"),
        );
        req.body = Some(ReqBody::json(&json!({"value":"private-body"})).unwrap());
        check_error(
            client
                .raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &option)
                .await
                .unwrap_err(),
        );
    }
    let queued = wiki
        .node
        .delete_with_options(&query, &option)
        .await
        .unwrap();
    assert_eq!(queued.task_id(), Some("private-result"));
    let err = wiki
        .space
        .delete("private-space", &option)
        .await
        .unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    drop(guard);
    let neighbor = ApiReq::new(
        http::Method::DELETE,
        "/open-apis/wiki/v2/spaces/id/nodes/token/detail",
    );
    let err = client
        .raw_request_typed_with_token::<Value>(neighbor, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(matches!(err,LarkError::Api(e) if e.msg=="neighbor"));
    assert_eq!(requests.lock().unwrap().len(), 9);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("/wiki/v2/spaces/:space_id/nodes/:node_token"));
    assert!(logs.contains("/wiki/v2/spaces/:space_id/nodes/move_docs_to_wiki"));
    assert!(!logs.contains("private-"));
    server.abort();
}
