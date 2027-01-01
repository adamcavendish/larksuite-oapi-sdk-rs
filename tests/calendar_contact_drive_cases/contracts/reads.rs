use larksuite_oapi_sdk_rs::service::calendar::{
    GetEventQuery, InstancesEventQuery, ListAttendeeQuery, ListChatMemberQuery, ListEventQuery,
};

use super::{
    CalendarEventSearchQuery, FileHistoryQuery, LarkError, ListSecureLabelsQuery, PageQuery,
    RequestOption, UserProfilesQuery, client_for, json, tenant, user,
};
use crate::common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};

#[tokio::test]
async fn event_cards_preserve_highlights_times_filters_and_opaque_cursors() {
    let start = "2026-04-23T15:00:00+08:00";
    let end = "2026-04-23T16:00:00+08:00";
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"has_more":true,"page_token":"a+/= #","items":[
            {"display_info":"Q2 <h>周会</h>","meta_data":{
                "calendar_id":"cal","event_id":"evt","summary":"Q2 周会","is_webinar":true,"app_link":"https://example.org/event",
                "start":{"date_time":start,"timezone":"Asia/Shanghai"},"end":{"date_time":end},"is_all_day":false
            }},
            {"meta_data":{"is_all_day":true,"start":{"date":"2026-05-01"}}},
            {"display_info":"restricted"},
            {"meta_data":{"start":{"timestamp":"1782910000"}}}
        ]})),
        success(json!({"has_more":false,"page_token":"stale","items":[]})),
        success(json!({"has_more":true,"page_token":""})),
        success(json!({"has_more":true})),
    ]).await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let query = CalendarEventSearchQuery::new("cal /?#%", "周会")
        .attendee_user_ids(&["u1", "u2"])
        .user_id_type("user_id")
        .calendar_ids(&["c1", "c2"])
        .attendee_chat_ids(&["oc"])
        .meeting_room_ids(&["omm"])
        .time_range(Some(start), Some(end))
        .page(PageQuery::new().page_size(30));
    let data = events
        .search_event(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let items = data.items.as_ref().unwrap();
    assert_eq!(items[0].display_info.as_deref(), Some("Q2 <h>周会</h>"));
    let hit = items[0].meta_data.as_ref().unwrap();
    assert_eq!(hit.is_all_day, Some(false));
    assert_eq!(hit.is_webinar, Some(true));
    assert_eq!(items[1].meta_data.as_ref().unwrap().is_webinar, None);
    assert_eq!(hit.calendar_id.as_deref(), Some("cal"));
    assert_eq!(hit.event_id.as_deref(), Some("evt"));
    assert_eq!(hit.summary.as_deref(), Some("Q2 周会"));
    assert_eq!(hit.app_link.as_deref(), Some("https://example.org/event"));
    assert_eq!(
        hit.start.as_ref().unwrap().date_time.as_deref(),
        Some(start)
    );
    assert_eq!(
        hit.start.as_ref().unwrap().timezone.as_deref(),
        Some("Asia/Shanghai")
    );
    assert_eq!(hit.end.as_ref().unwrap().date_time.as_deref(), Some(end));
    assert_eq!(
        items[1]
            .meta_data
            .as_ref()
            .unwrap()
            .start
            .as_ref()
            .unwrap()
            .date
            .as_deref(),
        Some("2026-05-01")
    );
    assert!(items[2].meta_data.is_none());
    let timed = items[3].meta_data.as_ref().unwrap().start.as_ref().unwrap();
    assert_eq!(timed.timestamp.as_deref(), Some("1782910000"));
    let cursor = data.next_page_token().unwrap();
    let next = query.page(query.page.page_token(cursor));
    let last = events
        .search_event(&next, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(last.next_page_token(), None);
    assert_eq!(last.page_token.as_deref(), Some("stale"));
    assert!(last.items.unwrap().is_empty());
    let minimal = CalendarEventSearchQuery::new("primary", "");
    let bounded = minimal.time_range(None, Some(end));
    for search in [bounded.time_range(None, None), bounded] {
        let result = events
            .search_event(&search, &tenant())
            .await
            .unwrap()
            .data
            .unwrap();
        assert_eq!(result.next_page_token(), None);
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    let target = "POST /open-apis/calendar/v4/calendars/cal%20%2F%3F%23%25/events/search_event";
    let body = json!({"query":"周会","filter":{
        "calendar_ids":["c1","c2"],"attendee_user_ids":["u1","u2"],
        "attendee_chat_ids":["oc"],"meeting_room_ids":["omm"],
        "time_range":{"start_time":start,"end_time":end}
    }});
    check(
        &requests[0],
        &format!("{target}?page_size=30&user_id_type=user_id"),
        "user",
        Some(body.clone()),
    );
    check(
        &requests[1],
        &format!("{target}?page_size=30&page_token=a%2B%2F%3D+%23&user_id_type=user_id"),
        "user",
        Some(body),
    );
    let primary = "POST /open-apis/calendar/v4/calendars/primary/events/search_event";
    check(&requests[2], primary, "tenant", Some(json!({"query":""})));
    check(
        &requests[3],
        primary,
        "tenant",
        Some(json!({"query":"","filter":{"time_range":{"end_time":end}}})),
    );
    server.abort();
}

#[tokio::test]
async fn share_info_has_no_body_and_uses_the_managed_tenant_token_for_reads() {
    let link = "https://example.org/calendar/share?token=a%2Fb";
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        http_response(504, ""),
        success(json!({"share_link":link})),
    ])
    .await;
    let client = client_for(addr);
    let info = client
        .calendar()
        .event
        .share_info("c/@", "ev ?#%", &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(info.data.unwrap().share_link.as_deref(), Some(link));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    for req in &requests[1..] {
        check(
            req,
            "POST /open-apis/calendar/v4/calendars/c%2F@/events/ev%20%3F%23%25/share_info",
            "managed",
            None,
        );
    }
    server.abort();
}

#[tokio::test]
async fn profile_query_preserves_missing_fields_false_and_empty_signatures() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"user_profiles":[{"user_id":"b","personal_status":{
            "personal_status_id":"42","title":"会议中","i18n_title":{"en_us":"In a meeting"},
            "icon_key":"GeneralInMeetingBusy","effective_interval":{"start":"123","extra":[1]},
            "is_not_disturb_mode":false
        },"description":{"default_value":"","i18n_value":{"en_us":"Hello"},"default_locale":"zh_cn"}},
        {"user_id":"a"}]})),
        success(json!({"user_profiles":[]})),
        success(json!({})),
    ]).await;
    let client = client_for(addr);
    let users = client.contact().user;
    let query = UserProfilesQuery::new(&["a", "b"])
        .user_id_type("union_id")
        .include_personal_status(true)
        .include_description(true);
    let profiles = users
        .batch_query_profiles(&query, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .user_profiles
        .unwrap();
    assert_eq!(profiles[0].user_id.as_deref(), Some("b"));
    let status = profiles[0].personal_status.as_ref().unwrap();
    assert_eq!(status.personal_status_id.as_deref(), Some("42"));
    assert_eq!(status.title.as_deref(), Some("会议中"));
    assert_eq!(status.i18n_title.as_ref().unwrap()["en_us"], "In a meeting");
    assert_eq!(
        status.effective_interval.as_ref().unwrap()["extra"],
        json!([1])
    );
    assert_eq!(status.is_not_disturb_mode, Some(false));
    let signature = profiles[0].description.as_ref().unwrap();
    assert_eq!(signature.default_value.as_deref(), Some(""));
    assert_eq!(signature.default_locale.as_deref(), Some("zh_cn"));
    assert_eq!(signature.i18n_value.as_ref().unwrap()["en_us"], "Hello");
    assert!(profiles[1].description.is_none() && profiles[1].personal_status.is_none());
    let minimal = UserProfilesQuery::new(&["ou"]);
    users
        .batch_query_profiles(&minimal.include_description(false), &user())
        .await
        .unwrap();
    users.batch_query_profiles(&minimal, &user()).await.unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let route = "POST /open-apis/profile/v2/user_profiles/batch_query";
    check(
        &requests[0],
        &format!("{route}?user_id_type=union_id"),
        "user",
        Some(json!({
            "user_ids":["a","b"], "query_option":{"include_description":true,"include_personal_status":true}
        })),
    );
    check(
        &requests[1],
        route,
        "user",
        Some(json!({"user_ids":["ou"],"query_option":{"include_description":false}})),
    );
    check(
        &requests[2],
        route,
        "user",
        Some(json!({"user_ids":["ou"]})),
    );
    server.abort();
}

#[tokio::test]
async fn personal_quota_preserves_decimal_strings_and_optional_limits() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "biz_infos":[{"name":"ccm","used":"9007199254740993","unlimited":false,"quota":"9223372036854775807"},
                         {"name":"future","unlimited":true}],
            "is_tenant_quota_exceeded":false,
            "user_quota":{"id":"7000000000000000000","limit":"100","usage":"0","type":1},
            "department_quota":{"id":"dep","type":2}
        })),
        success(json!({})),
    ]).await;
    let client = client_for(addr);
    let quota = client.drive_v2().quota_details();
    let data = quota.get("me/?#", &user()).await.unwrap().data.unwrap();
    let items = data.biz_infos.unwrap();
    assert_eq!(items[0].used.as_deref(), Some("9007199254740993"));
    assert_eq!(items[0].quota.as_deref(), Some("9223372036854775807"));
    assert_eq!(items[0].unlimited, Some(false));
    assert_eq!(items[1].name.as_deref(), Some("future"));
    assert!(items[1].quota.is_none());
    assert_eq!(data.is_tenant_quota_exceeded, Some(false));
    let personal = data.user_quota.unwrap();
    assert_eq!(personal.id.as_deref(), Some("7000000000000000000"));
    assert_eq!(personal.usage.as_deref(), Some("0"));
    assert_eq!(personal.type_, Some(1));
    assert_eq!(data.department_quota.unwrap().type_, Some(2));
    assert!(
        quota
            .get("user_id", &user())
            .await
            .unwrap()
            .data
            .unwrap()
            .department_quota
            .is_none()
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "GET /open-apis/drive/v2/quota_details/me%2F%3F%23",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn file_history_resumes_from_the_last_edit_even_when_deleted() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"has_more":true,"items":[
            {"version":"7633658129540910621","name":"report.md","edit_time":1777013761763_i64,
             "edit_user_id":"ou_a","size":"12345","type":1,"tag":7,"is_deleted":false},
            {"version":7633658129540910622_u64,"edit_time":"001777013770000",
             "size":0,"type":99,"is_deleted":true}
        ]})),
        success(json!({"has_more":false,"items":[{"edit_time":"12"}]})),
    ])
    .await;
    let client = client_for(addr);
    let files = client.drive().file;
    let query = FileHistoryQuery::new("文/%");
    let first = files.history(&query, &user()).await.unwrap().data.unwrap();
    let items = first.items.as_deref().unwrap();
    assert_eq!(items[0].version.as_deref(), Some("7633658129540910621"));
    assert_eq!(items[0].name.as_deref(), Some("report.md"));
    assert_eq!(items[0].edit_time.as_deref(), Some("1777013761763"));
    assert_eq!(items[0].edit_user_id.as_deref(), Some("ou_a"));
    assert_eq!(items[0].size.as_deref(), Some("12345"));
    assert_eq!(items[0].tag, Some(7));
    assert_eq!(items[0].is_deleted, Some(false));
    assert_eq!(items[1].version.as_deref(), Some("7633658129540910622"));
    assert_eq!(items[1].type_, Some(99));
    assert_eq!(items[1].tag, None);
    assert_eq!(items[1].is_deleted, Some(true));
    assert_eq!(items[1].size.as_deref(), Some("0"));
    let cursor = first.next_cursor().unwrap();
    assert_eq!(cursor, "001777013770000");
    let next = query.page_size(200).last_edit_time(cursor);
    let last = files.history(&next, &tenant()).await.unwrap().data.unwrap();
    assert_eq!(last.next_cursor(), None);
    assert_eq!(last.items.unwrap()[0].is_deleted, None);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "GET /open-apis/drive/v1/files/%E6%96%87%2F%25/history?only_tag=true&page_size=20",
        "user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/drive/v1/files/%E6%96%87%2F%25/history?last_edit_time=001777013770000&only_tag=true&page_size=200",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn file_history_never_invents_a_cursor_for_an_incomplete_page() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"has_more":true,"items":[]})),
        success(json!({"has_more":true,"items":[{"edit_time":"23"},{"edit_time":null}]})),
        success(json!({"has_more":true,"items":[{"edit_time":"bad"}]})),
        success(json!({"items":[{"edit_time":"1"}]})),
    ])
    .await;
    let client = client_for(addr);
    let query = FileHistoryQuery::new("file").page_size(1);
    for _ in 0..4 {
        let data = client
            .drive()
            .file
            .history(&query, &tenant())
            .await
            .unwrap()
            .data
            .unwrap();
        assert_eq!(data.next_cursor(), None);
    }
    assert_eq!(requests.lock().unwrap().len(), 4);
    server.abort();
}

#[tokio::test]
async fn file_downloads_keep_the_version_distinct_from_latest_and_preserve_bytes() {
    let body = r#"{"code":123,"msg":"ordinary JSON file"}"#;
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(200, "Content-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"report.md\"\r\n", "v7\0bytes"),
        http_response(200, body),
        http_response(200, "latest"),
        http_response(404, r#"{"msg":"private-file"}"#),
    ]).await;
    let client = client_for(addr);
    let files = client.drive().file;
    let snapshot = files
        .download_version("文/%", "7633658129540910621", &user())
        .await
        .unwrap();
    assert_eq!(snapshot.file_name.as_deref(), Some("report.md"));
    assert_eq!(snapshot.data, b"v7\0bytes");
    let json = files
        .download_version(
            "file",
            "00007",
            &RequestOption {
                file_download: true,
                ..tenant()
            },
        )
        .await
        .unwrap();
    assert_eq!(json.data, body.as_bytes());
    let latest = files.download("file", &tenant()).await.unwrap();
    assert_eq!(latest.data, b"latest");
    let error = files
        .download_version("file", "8", &tenant())
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Transport(_)));
    assert!(!format!("{error:?}").contains("private-file"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "GET /open-apis/drive/v1/files/%E6%96%87%2F%25/download?version=7633658129540910621",
        "user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/drive/v1/files/file/download?version=00007",
        "tenant",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/drive/v1/files/file/download",
        "tenant",
        None,
    );
    check(
        &requests[3],
        "GET /open-apis/drive/v1/files/file/download?version=8",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn invalid_history_and_version_inputs_fail_before_managed_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let files = client.drive().file;
    let option = RequestOption::default();
    let query = FileHistoryQuery::new("file");
    assert!(matches!(
        client
            .drive()
            .media
            .preview_result("file", Some("  "), &option)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    for token in ["", " ", ".", ".."] {
        assert!(matches!(
            client
                .drive()
                .media
                .preview_result(token, None, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            files.history(&FileHistoryQuery::new(token), &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            files.download_version(token, "7", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            files.revert_version(token, "7", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            files.delete_version(token, "7", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for size in [0, 201] {
        assert!(matches!(
            files.history(&query.page_size(size), &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for value in [
        "",
        " ",
        "-1",
        "1.0",
        "７",
        "1&version=2",
        "12345678901234567890",
    ] {
        assert!(matches!(
            files.history(&query.last_edit_time(value), &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            files.download_version("file", value, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            files.revert_version("file", value, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            files.delete_version("file", value, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn history_version_round_trips_with_one_managed_tenant_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        success(json!({"items":[{"tag":7,"version":"0000000000000000012"}]})),
        http_response_with_headers(
            200,
            "Content-Type: application/octet-stream\r\n",
            "snapshot",
        ),
    ])
    .await;
    let client = client_for(addr);
    let files = client.drive().file;
    let option = RequestOption::default();
    let page = files
        .history(&FileHistoryQuery::new("file"), &option)
        .await
        .unwrap()
        .data
        .unwrap();
    let entries = page.items.unwrap();
    let version = entries[0].version.as_deref().unwrap();
    let download = files
        .download_version("file", version, &option)
        .await
        .unwrap();
    assert_eq!(download.data, b"snapshot");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    check(
        &requests[1],
        "GET /open-apis/drive/v1/files/file/history?only_tag=true&page_size=20",
        "managed",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/drive/v1/files/file/download?version=0000000000000000012",
        "managed",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn preview_result_preserves_candidate_order_codes_and_reasons_without_downloading() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({
        "version": "0007",
        "preview_results": [
            {"preview_type": 0, "preview_status": 0, "type": "pdf", "status": "other"},
            {"preview_type": "14", "preview_status": "1", "reason": "processing", "message": "other"},
            {"type_code": 16, "status_code": 7, "status_msg": "unsupported"},
            {"type": "future", "status": -1, "detail": "unknown"},
            {"preview_type": 99, "preview_status": null},
            {"preview_type": null, "preview_status": "future"}
        ]
    }))]).await;
    let client = client_for(addr);
    let response = client
        .drive()
        .media
        .preview_result("file/文%?", Some(" 0007 "), &user())
        .await
        .unwrap();
    assert!(response.success());
    let data = response.data.unwrap();
    assert_eq!(data.version.as_deref(), Some("0007"));
    let candidates = data.preview_results.unwrap();
    let expected = [
        (Some("0"), Some("0"), None, true),
        (Some("14"), Some("1"), Some("processing"), false),
        (Some("16"), Some("7"), Some("unsupported"), false),
        (Some("future"), Some("-1"), Some("unknown"), false),
        (Some("99"), None, None, false),
        (None, Some("future"), None, false),
    ];
    assert_eq!(candidates.len(), expected.len());
    for (item, expected) in candidates.iter().zip(expected) {
        assert_eq!(
            (
                item.preview_type.as_deref(),
                item.preview_status.as_deref(),
                item.reason.as_deref(),
                item.is_ready()
            ),
            expected
        );
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/drive/v1/medias/file%2F%E6%96%87%25%3F/preview_result",
        "user",
        Some(json!({"version":"0007"})),
    );
    server.abort();
}

#[tokio::test]
async fn preview_result_pins_the_resolved_version_for_an_explicit_download() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        success(json!({
            "version":7633658129540910621_u64,
            "preview_results":[{"preview_type":"0","preview_status":"0"}]
        })),
        http_response_with_headers(200, "Content-Type: application/pdf\r\n", "%PDF"),
    ])
    .await;
    let client = client_for(addr);
    let media = client.drive().media;
    let option = RequestOption::default();
    let data = media
        .preview_result("file", None, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(requests.lock().unwrap().len(), 2);
    let candidates = data.preview_results.unwrap();
    assert!(candidates[0].is_ready());
    let kind = candidates[0].preview_type.as_deref().unwrap();
    let download = media
        .preview_download("file", kind, data.version.as_deref(), &option)
        .await
        .unwrap();
    assert_eq!(download.data, b"%PDF");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    check(
        &requests[1],
        "POST /open-apis/drive/v1/medias/file/preview_result",
        "managed",
        Some(json!({})),
    );
    check(
        &requests[2],
        "GET /open-apis/drive/v1/medias/file/preview_download?preview_type=0&version=7633658129540910621",
        "managed",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn preview_result_distinguishes_empty_and_missing_candidates_without_polling() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"preview_results":[]})),
        success(json!({})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let media = client.drive().media;
    let option = tenant();
    let empty = media
        .preview_result("file", None, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(empty.version.is_none());
    assert!(empty.preview_results.unwrap().is_empty());
    let missing = media
        .preview_result("file", None, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(missing.preview_results.is_none());
    assert!(
        media
            .preview_result("file", None, &option)
            .await
            .unwrap()
            .data
            .is_none()
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for request in requests.iter() {
        check(
            request,
            "POST /open-apis/drive/v1/medias/file/preview_result",
            "tenant",
            Some(json!({})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn secure_labels_keep_user_order_decimal_ids_and_opaque_cursors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "items": [{"id":"7217780879644737540","name":"L1"}, {"id":"0007"}, {"name":"L2"}],
            "has_more": true, "page_token": "next+/= #"
        })),
        success(json!({"items":[],"has_more":false})),
        success(json!({})),
    ])
    .await;
    let client = client_for(addr);
    let labels = client.drive_v2().secure_labels();
    let option = user();
    let query = ListSecureLabelsQuery::new();
    let data = labels.list(&query, &option).await.unwrap().data.unwrap();
    assert_eq!(data.has_more, Some(true));
    let items = data.items.unwrap();
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].id.as_deref(), Some("7217780879644737540"));
    assert_eq!(items[0].name.as_deref(), Some("L1"));
    assert_eq!(items[1].id.as_deref(), Some("0007"));
    assert!(items[1].name.is_none() && items[2].id.is_none());
    let next = query.lang("ja").page(
        PageQuery::new()
            .page_size(1)
            .page_token(data.page_token.as_deref()),
    );
    let data = labels.list(&next, &option).await.unwrap().data.unwrap();
    assert_eq!(data.has_more, Some(false));
    assert!(data.items.unwrap().is_empty() && data.page_token.is_none());
    let empty = query.lang("en").page(PageQuery::new().page_token(""));
    let data = labels.list(&empty, &option).await.unwrap().data.unwrap();
    assert!(data.items.is_none() && data.has_more.is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/drive/v2/my_secure_labels?page_size=10",
        "user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/drive/v2/my_secure_labels?lang=ja&page_size=1&page_token=next%2B%2F%3D+%23",
        "user",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/drive/v2/my_secure_labels?lang=en&page_size=10",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn drive_root_lookup_uses_the_selected_identity_and_requires_a_token() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"token":"user-root"})),
        success(json!({"token":"app-root"})),
        success(json!({})),
        success(json!({"token":" "})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let meta = client.drive().meta;
    for (option, expected) in [(user(), "user-root"), (tenant(), "app-root")] {
        let root = meta.root_folder(&option).await.unwrap().data.unwrap();
        assert_eq!(root.token, expected);
    }
    for _ in 0..3 {
        assert!(meta.root_folder(&user()).await.is_err());
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    for (request, token) in requests.iter().zip(["user", "tenant"]) {
        check(
            request,
            "GET /open-apis/drive/explorer/v2/root_folder/meta",
            token,
            None,
        );
    }
    server.abort();
}

#[tokio::test]
async fn wiki_move_task_reads_preserve_signed_ids_and_distinguish_completion_from_submission() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"task":{"move_wiki_to_docs_result":{"status":1}}})),
        success(json!({"task":{"move_wiki_to_docs_result":{"status":0,"obj_type":"docx","obj_token":"doc","url":"https://example.org/docx/doc"}}})),
        success(json!({"task":{"task_id":"echo","move_wiki_to_docs_result":{"status":-1,"status_msg":"failed"}}})),
        success(json!({"task":{"move_wiki_to_docs_result":{"status":9}}})),
        success(json!({"task":{"move_result":{"status":0}}})),
        success(json!({"task":{"move_wiki_to_docs_result":{}}})),
        http_response(200, r#"{"code":0}"#),
        success(json!({"task":{"other":true}})),
    ]).await;
    let client = client_for(addr);
    let tasks = client.wiki_v2().task;
    let option = user();
    let read = || tasks.get_move_to_drive("signed/+%=", &option);
    let pending = read().await.unwrap().data.unwrap().task;
    assert!(pending.task_id.is_none());
    assert_eq!(pending.move_wiki_to_docs_result.status, 1);
    assert_eq!(requests.lock().unwrap().len(), 1);
    let done = read()
        .await
        .unwrap()
        .data
        .unwrap()
        .task
        .move_wiki_to_docs_result;
    assert_eq!(done.status, 0);
    assert_eq!(done.obj_token.as_deref(), Some("doc"));
    assert_eq!(done.obj_type.as_deref(), Some("docx"));
    assert_eq!(done.url.as_deref(), Some("https://example.org/docx/doc"));
    let failed = tasks
        .get_move_to_drive("task", &tenant())
        .await
        .unwrap()
        .data
        .unwrap()
        .task;
    assert_eq!(failed.task_id.as_deref(), Some("echo"));
    assert_eq!(failed.move_wiki_to_docs_result.status, -1);
    assert_eq!(
        failed.move_wiki_to_docs_result.status_msg.as_deref(),
        Some("failed")
    );
    assert_eq!(
        read()
            .await
            .unwrap()
            .data
            .unwrap()
            .task
            .move_wiki_to_docs_result
            .status,
        9
    );
    for _ in 0..3 {
        assert!(read().await.is_err());
    }
    let generic = tasks
        .get("id", "move", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(generic.task.unwrap()["other"], true);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 8);
    check(
        &requests[0],
        "GET /open-apis/wiki/v2/tasks/signed%2F+%25=?task_type=move_wiki_to_docs",
        "user",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/wiki/v2/tasks/task?task_type=move_wiki_to_docs",
        "tenant",
        None,
    );
    check(
        &requests[7],
        "GET /open-apis/wiki/v2/tasks/id?task_type=move",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn calendar_event_details_and_lists_retain_optional_fields_and_query_options() {
    let event = json!({
        "event_id":"id","description_rich":"<p>Review</p>", "self_rsvp_status":"accept",
        "attachments":[{"file_token":"file","file_size":"9007199254740993","name":"notes","is_deleted":false}],
        "schemas":[{"ui_name":"button","ui_status":"active","app_link":"https://example.org"}],
        "event_check_in":{"enable_check_in":true,"need_notify_attendees":false,
            "check_in_start_time":{"time_type":"before_event_start","duration":5},
            "check_in_end_time":{"time_type":"after_event_end","duration":0}},
        "create_time":"1783000000","source":"external","is_external":true,"is_webinar":false,
        "vchat":{"meeting_settings":{"open_lobby":false,"assign_hosts":["host"],"allow_attendees_start":true}},
        "attendees":[],"has_more_attendee":false
    });
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"event":event})),
        success(json!({"items":[event],"has_more":true,"page_token":"next"})),
        success(json!({"event":{"summary":"simple"}})),
        success(json!({"items":[]})),
    ])
    .await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let detail = GetEventQuery::new("cal/%", "id?#")
        .user_id_type("open_id")
        .need_meeting_settings(true)
        .need_attendee(false)
        .max_attendee_num(100)
        .op_user_id("ou_1");
    let found = events
        .get_by_query(&detail, &tenant())
        .await
        .unwrap()
        .data
        .unwrap()
        .event
        .unwrap();
    assert_eq!(json!(found), event);
    let list = ListEventQuery::new("cal/%")
        .page_size(20)
        .page_token("a+/=")
        .op_user_id("ou_1")
        .user_id_type("open_id");
    let page = events
        .list_by_query(&list, &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(page.page_token.as_deref(), Some("next"));
    assert_eq!(json!(page.items[0]), event);
    let simple = events
        .get("cal", "id", None, &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .event
        .unwrap();
    assert_eq!(json!(simple), json!({"summary":"simple"}));
    events
        .list_by_query(&ListEventQuery::new("cal"), &user())
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "GET /open-apis/calendar/v4/calendars/cal%2F%25/events/id%3F%23?max_attendee_num=100&need_attendee=false&need_meeting_settings=true&op_user_id=ou_1&user_id_type=open_id",
        "tenant",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/calendar/v4/calendars/cal%2F%25/events?op_user_id=ou_1&page_size=20&page_token=a%2B%2F%3D&user_id_type=open_id",
        "tenant",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/calendar/v4/calendars/cal/events/id",
        "user",
        None,
    );
    check(
        &requests[3],
        "GET /open-apis/calendar/v4/calendars/cal/events",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn event_relations_keep_all_ids_notes_and_per_instance_failures() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"instance_relation_infos":[{
            "instance_id":"one","meeting_instance_ids":["001","002"],
            "meeting_urls":["https://example.org/b","https://example.org/a"],"meeting_notes":["a","b"],"ai_meeting_notes":["ai"]
        }],"failed_instance_ids":[]})),
        success(json!({"failed_instance_ids":[{"instance_id":"two","fail_msg":"No Permission"}]})),
    ]).await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let data = events
        .get_instance_relation("cal/1", "one", &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let infos = data.instance_relation_infos.unwrap();
    assert_eq!(infos[0].instance_id.as_deref(), Some("one"));
    assert_eq!(
        infos[0].meeting_instance_ids.as_ref().unwrap(),
        &["001", "002"]
    );
    assert_eq!(
        infos[0].meeting_urls.as_ref().unwrap(),
        &["https://example.org/b", "https://example.org/a"]
    );
    assert_eq!(infos[0].meeting_notes.as_ref().unwrap(), &["a", "b"]);
    assert_eq!(infos[0].ai_meeting_notes.as_ref().unwrap(), &["ai"]);
    assert!(data.failed_instance_ids.unwrap().is_empty());
    let data = events
        .get_instance_relation("cal/1", "two", &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(data.instance_relation_infos.is_none());
    let failures = data.failed_instance_ids.unwrap();
    assert_eq!(failures[0].instance_id.as_deref(), Some("two"));
    assert_eq!(failures[0].fail_msg.as_deref(), Some("No Permission"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for (request, id) in requests.iter().zip(["one", "two"]) {
        check(
            request,
            "POST /open-apis/calendar/v4/calendars/cal%2F1/events/mget_instance_relation_info",
            "user",
            Some(
                json!({"instance_ids":[id],"need_meeting_instance_ids":true,"need_meeting_notes":true,"need_ai_meeting_notes":false}),
            ),
        );
    }
    server.abort();
}

#[tokio::test]
async fn invalid_event_filters_and_credentials_fail_before_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let query = GetEventQuery::new("cal", "id");
    let list = ListEventQuery::new("cal");
    for err in [
        events
            .get_by_query(&query.max_attendee_num(-1), &user())
            .await
            .unwrap_err(),
        events
            .get_by_query(&query.max_attendee_num(101), &user())
            .await
            .unwrap_err(),
        events
            .get_by_query(&query.op_user_id("ou_1"), &user())
            .await
            .unwrap_err(),
        events
            .list_by_query(&list.op_user_id("ou_1"), &user())
            .await
            .unwrap_err(),
        events
            .list_by_query(&list.op_user_id("  "), &tenant())
            .await
            .unwrap_err(),
        events
            .get_instance_relation("cal", "one", &tenant())
            .await
            .unwrap_err(),
        events
            .get_instance_relation("cal", "one", &RequestOption::default())
            .await
            .unwrap_err(),
        events
            .get_instance_relation("cal", "  ", &user())
            .await
            .unwrap_err(),
        events
            .get_instance_relation("..", "one", &user())
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn attendee_pages_preserve_room_forms_operator_and_member_cursors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"type":"resource","room_id":"room","resource_customization":[
            {"index_key":"form","input_content":"projector"}
        ]}],"has_more":true,"page_token":"a +/="})),
        success(json!({"items":[{"type":"chat","attendee_id":"a/b","webinar_role":"audience"}],"has_more":false})),
        success(json!({"items":[{"open_id":"member","rsvp_status":"accept"}],"has_more":true,"page_token":"opaque"})),
        success(json!({"items":[]})),
    ]).await;
    let client = client_for(addr);
    let calendar = client.calendar();
    let base = ListAttendeeQuery::new("cal/%", "会/1")
        .page_size(100)
        .op_user_id("u +")
        .user_id_type("open_id");
    let first = calendar
        .attendee
        .list_by_query(&base.need_resource_customization(true), &tenant())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(first.has_more, Some(true));
    assert!(first.filtered_users.is_none());
    assert!(first.items[0].webinar_role.is_none());
    let form = &first.items[0].resource_customization.as_ref().unwrap()[0];
    assert_eq!(form.input_content.as_deref(), Some("projector"));
    let second = calendar
        .attendee
        .list_by_query(
            &base
                .need_resource_customization(false)
                .page_token(first.page_token.as_deref()),
            &tenant(),
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(second.has_more, Some(false));
    assert_eq!(second.items[0].webinar_role.as_deref(), Some("audience"));
    let id = second.items[0].attendee_id.as_deref().unwrap();
    let members = calendar
        .attendee_chat_member
        .list_by_query(
            &ListChatMemberQuery::new("cal/%", "会/1", id)
                .op_user_id("u +")
                .page_token("c+/")
                .page_size(12),
            &tenant(),
        )
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(members.items[0].open_id.as_deref(), Some("member"));
    assert_eq!(members.page_token.as_deref(), Some("opaque"));
    calendar
        .attendee
        .list("cal", "evt", None, None, None, &user())
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    let path = "GET /open-apis/calendar/v4/calendars/cal%2F%25/events/%E4%BC%9A%2F1/attendees";
    check(
        &requests[0],
        &format!(
            "{path}?need_resource_customization=true&op_user_id=u+%2B&page_size=100&user_id_type=open_id"
        ),
        "tenant",
        None,
    );
    check(
        &requests[1],
        &format!(
            "{path}?need_resource_customization=false&op_user_id=u+%2B&page_size=100&page_token=a+%2B%2F%3D&user_id_type=open_id"
        ),
        "tenant",
        None,
    );
    check(
        &requests[2],
        &format!("{path}/a%2Fb/chat_members?op_user_id=u+%2B&page_size=12&page_token=c%2B%2F"),
        "tenant",
        None,
    );
    check(
        &requests[3],
        "GET /open-apis/calendar/v4/calendars/cal/events/evt/attendees",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn attendee_reads_validate_ids_and_tenant_only_operator_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let client = client_for(addr);
    let calendar = client.calendar();
    let attendees = ListAttendeeQuery::new("cal", "evt");
    let members = ListChatMemberQuery::new("cal", "evt", "att");
    for (id, option) in [
        (" ", tenant()),
        ("other", user()),
        (
            "other",
            RequestOption {
                file_download: true,
                ..tenant()
            },
        ),
    ] {
        assert!(matches!(
            calendar
                .attendee
                .list_by_query(&attendees.op_user_id(id), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            calendar
                .attendee_chat_member
                .list_by_query(&members.op_user_id(id), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let managed = RequestOption::default();
    for invalid in [
        attendees.page_size(101),
        ListAttendeeQuery::new("..", "evt"),
        ListAttendeeQuery::new("cal", " "),
    ] {
        assert!(matches!(
            calendar.attendee.list_by_query(&invalid, &managed).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(matches!(
        calendar
            .attendee_chat_member
            .list_by_query(&ListChatMemberQuery::new("cal", "evt", "."), &managed)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn calendar_range_splits_at_forty_days_and_keeps_distinct_or_incomplete_occurrences() {
    let timed = json!({"event_id":"t","start_time":{"timestamp":"1"},"end_time":{"timestamp":"2000000"},
        "self_rsvp_status":"tentative","description":"plain","description_rich":"**rich**"});
    let all_day =
        json!({"event_id":"a","start_time":{"date":"2026-01-01"},"end_time":{"date":"2026-01-25"}});
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[timed, all_day, {"event_id":"restricted"}]})),
        success(json!({"items":[timed, all_day, {"event_id":"restricted"},
            {"event_id":"t","start_time":{"timestamp":"1"},"end_time":{"timestamp":"2000001"}},
            {"event_id":"a","start_time":{"date":"2026-01-26"},"end_time":{"date":"2026-01-27"}},
            {"status":"cancelled","is_exception":true}]})),
    ])
    .await;
    let client = client_for(addr);
    let result = client
        .calendar()
        .event
        .instance_view_range("文/%", 0, 40 * 86400, Some("open_id"), &tenant())
        .await
        .unwrap();
    assert_eq!(result.len(), 7);
    assert_eq!(result[0].self_rsvp_status.as_deref(), Some("tentative"));
    assert_eq!(result[0].description.as_deref(), Some("plain"));
    assert_eq!(result[0].description_rich.as_deref(), Some("**rich**"));
    assert_eq!(result[1].event_id.as_deref(), Some("a"));
    assert_eq!(result[2].event_id.as_deref(), Some("restricted"));
    assert_eq!(result[3].event_id.as_deref(), Some("restricted"));
    assert_eq!(result[4].event_id.as_deref(), Some("t"));
    assert_eq!(result[5].event_id.as_deref(), Some("a"));
    assert_eq!(result[6].status.as_deref(), Some("cancelled"));
    assert_eq!(result[6].is_exception, Some(true));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for (request, (start, end)) in requests.iter().zip([(0, 1728000), (1728001, 3456000)]) {
        check(
            request,
            &format!(
                "GET /open-apis/calendar/v4/calendars/%E6%96%87%2F%25/events/instance_view?end_time={end}&start_time={start}&user_id_type=open_id"
            ),
            "tenant",
            None,
        );
    }
    server.abort();
}

#[tokio::test]
async fn calendar_range_recovers_only_from_view_limits_and_keeps_failed_window_errors() {
    let range_error = http_response(200, r#"{"code":193103,"msg":"range","data":"invalid"}"#);
    let dense_error = http_response_with_headers(
        400,
        "X-Tt-Logid: dense-id\r\n",
        r#"{"code":193104,"msg":"private"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        range_error.clone(),
        dense_error.clone(),
        success(json!({"items":[{"event_id":"first"}]})),
        success(json!({"items":[]})),
        success(json!({"items":[{"event_id":"last"}]})),
        range_error.clone(),
        success(json!({"items":[{"event_id":"partial"}]})),
        http_response(200, r#"{"code":193105,"msg":"private"}"#),
        dense_error,
        range_error.clone(),
        range_error,
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let result = events
        .instance_view_range("cal", 0, 20000, None, &user())
        .await
        .unwrap();
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].event_id.as_deref(), Some("first"));
    assert_eq!(result[1].event_id.as_deref(), Some("last"));
    for (request, (start, end)) in requests.lock().unwrap().iter().zip([
        (0, 20000),
        (0, 10000),
        (0, 5000),
        (5001, 10000),
        (10001, 20000),
    ]) {
        check(
            request,
            &format!(
                "GET /open-apis/calendar/v4/calendars/cal/events/instance_view?end_time={end}&start_time={start}"
            ),
            "user",
            None,
        );
    }
    for (end, code) in [(20000, 193105), (7200, 193104), (1, 193103)] {
        let error = events
            .instance_view_range("cal", 0, end, None, &user())
            .await
            .unwrap_err();
        let LarkError::Api(error) = error else {
            panic!("expected platform error")
        };
        assert_eq!(error.code, code);
        assert!(!error.msg.contains("private"));
        if code == 193104 {
            assert_eq!(error.error.unwrap().log_id.as_deref(), Some("dense-id"));
        }
    }
    let err = events
        .instance_view("cal", Some("0"), Some("10000"), None, &user())
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.code == 193103));
    assert!(
        events
            .instance_view_range("cal", 0, 10, None, &user())
            .await
            .is_err()
    );
    assert_eq!(requests.lock().unwrap().len(), 12);
    server.abort();
}

#[tokio::test]
async fn calendar_range_bounds_splitting_and_rejects_invalid_inputs_before_io() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![
            http_response(200, r#"{"code":193103,"msg":"range"}"#);
            11
        ])
        .await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let managed = RequestOption::default();
    for (id, start, end) in [
        (".", 0, 10),
        ("cal", 2, 1),
        ("cal", i64::MIN, i64::MAX),
        ("cal", 0, 40 * 86400 * 1024),
    ] {
        assert!(matches!(
            events
                .instance_view_range(id, start, end, None, &managed)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    let invalid = RequestOption {
        file_download: true,
        ..user()
    };
    assert!(matches!(
        events
            .instance_view_range("cal", 0, 1, None, &invalid)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(matches!(
        events
            .instances("cal", "..", None, None, None, None, &managed)
            .await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
    let error = events
        .instance_view_range("cal", i64::MAX - 100000, i64::MAX, None, &user())
        .await
        .unwrap_err();
    assert!(matches!(error, LarkError::Api(e) if e.code == 193103));
    assert_eq!(requests.lock().unwrap().len(), 11);
    server.abort();
}

#[tokio::test]
async fn recurring_instances_resume_lazily_and_preserve_exceptions_and_cursors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"event_id":"first","is_webinar":false,"description_rich":"# notes","self_rsvp_status":"accept"},
            {"event_id":"second","is_exception":true,"status":"cancelled"}],"has_more":true,"page_token":"a +/="})),
        success(json!({"items":[{"event_id":"last"}],"has_more":false})),
        success(json!({"items":[],"has_more":false})),
    ]).await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let query = InstancesEventQuery::new("c/%", "会/1")
        .start_time("10")
        .end_time("90")
        .page_size(2)
        .page_token("seed +");
    let mut iter = events.instances_iterator_by_query(&query).limit(3);
    assert!(requests.lock().unwrap().is_empty());
    let first = iter.next(&user()).await.unwrap().unwrap();
    assert_eq!(first.description_rich.as_deref(), Some("# notes"));
    assert_eq!(first.is_webinar, Some(false));
    assert_eq!(first.self_rsvp_status.as_deref(), Some("accept"));
    assert_eq!(iter.next_page_token(), Some("a +/="));
    let second = iter.next(&user()).await.unwrap().unwrap();
    assert_eq!(second.is_exception, Some(true));
    assert_eq!(second.is_webinar, None);
    assert_eq!(second.status.as_deref(), Some("cancelled"));
    assert_eq!(requests.lock().unwrap().len(), 1);
    assert_eq!(
        iter.next(&user())
            .await
            .unwrap()
            .unwrap()
            .event_id
            .as_deref(),
        Some("last")
    );
    assert!(iter.next(&user()).await.unwrap().is_none());
    let mut empty = events
        .instances_iterator_by_query(&query)
        .page_token("resume");
    assert!(empty.next(&user()).await.unwrap().is_none());
    assert!(empty.next(&user()).await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for (request, token) in requests.iter().zip(["seed+%2B", "a+%2B%2F%3D", "resume"]) {
        check(
            request,
            &format!(
                "GET /open-apis/calendar/v4/calendars/c%2F%25/events/%E4%BC%9A%2F1/instances?end_time=90&page_size=2&page_token={token}&start_time=10"
            ),
            "user",
            None,
        );
    }
    server.abort();
}

#[tokio::test]
async fn recurring_instances_stop_on_limits_and_reject_stalled_or_missing_cursors() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[{"event_id":"one"}],"has_more":true,"page_token":"next"})),
        success(json!({"items":[{"event_id":"duplicate"}],"has_more":true,"page_token":"seed"})),
        success(json!({"items":[{"event_id":"lost"}],"has_more":true})),
    ])
    .await;
    let client = client_for(addr);
    let events = client.calendar().event;
    let query = InstancesEventQuery::new("cal", "evt")
        .start_time("1")
        .end_time("2")
        .page_token("seed");
    let mut limited = events.instances_iterator_by_query(&query).limit(1);
    assert!(limited.next(&tenant()).await.unwrap().is_some());
    assert!(limited.next(&tenant()).await.unwrap().is_none());
    assert_eq!(limited.next_page_token(), Some("next"));
    let mut repeated = events.instances_iterator_by_query(&query);
    assert!(repeated.next(&tenant()).await.is_err());
    assert!(repeated.next(&tenant()).await.unwrap().is_none());
    let mut missing = events.instances_iterator_by_query(&query);
    assert!(missing.next(&tenant()).await.is_err());
    assert_eq!(requests.lock().unwrap().len(), 3);
    server.abort();
}

#[tokio::test]
async fn wiki_delete_tasks_use_distinct_result_keys_and_preserve_unknown_statuses() {
    use larksuite_oapi_sdk_rs::service::wiki::WikiTaskState;

    let (addr,server,requests)=mock_server_with_requests(vec![
        success(json!({"task":{"simple_task_result":{"status":"failed"}}})),
        success(json!({"task":{"task_id":"echo","delete_space_result":{"status":"processing","status_msg":"queued"}}})),
        success(json!({"task":{"simple_task_result":{"status":" SUCCESS "}}})),
        success(json!({"task":{"simple_task_result":{"status":"failure"}}})),
        success(json!({"task":{"simple_task_result":{"status":"paused"}}})),
        success(json!({"task":{"simple_task_result":{"status":"success"}}})),
        success(json!({"task":{"delete_space_result":{"status":"success"}}})),
        success(json!({"task":{"simple_task_result":{}}})),
        http_response(200,r#"{"code":0}"#),
        success(json!({"task":{"custom":true}})),
    ]).await;
    let client = client_for(addr);
    let tasks = client.wiki_v2().task;
    let option = user();
    let read = || tasks.get_delete_node("job/%文", &option);
    let failed = read().await.unwrap();
    assert!(failed.success());
    let task = failed.data.unwrap().task;
    assert!(task.task_id.is_none());
    assert_eq!(task.simple_task_result.state(), WikiTaskState::Failed);
    let space = tasks
        .get_delete_space("space/job", &tenant())
        .await
        .unwrap()
        .data
        .unwrap()
        .task;
    assert_eq!(space.task_id.as_deref(), Some("echo"));
    assert_eq!(space.delete_space_result.state(), WikiTaskState::Processing);
    assert_eq!(
        space.delete_space_result.status_msg.as_deref(),
        Some("queued")
    );
    for (raw, state) in [
        (" SUCCESS ", WikiTaskState::Succeeded),
        ("failure", WikiTaskState::Failed),
        ("paused", WikiTaskState::Unknown),
    ] {
        let result = read().await.unwrap().data.unwrap().task.simple_task_result;
        assert_eq!(result.status, raw);
        assert_eq!(result.state(), state);
    }
    assert!(tasks.get_delete_space("job", &option).await.is_err());
    for _ in 0..3 {
        assert!(read().await.is_err());
    }
    let generic = tasks
        .get("job/%文", "custom", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(generic.task.unwrap()["custom"], true);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 10);
    check(
        &requests[0],
        "GET /open-apis/wiki/v2/tasks/job%2F%25%E6%96%87?task_type=delete_node",
        "user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/wiki/v2/tasks/space%2Fjob?task_type=delete_space",
        "tenant",
        None,
    );
    check(
        &requests[9],
        "GET /open-apis/wiki/v2/tasks/job%2F%25%E6%96%87?task_type=custom",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn wiki_move_tasks_keep_all_results_and_require_explicit_success() {
    use larksuite_oapi_sdk_rs::service::wiki::WikiTaskState;

    let (addr,server,requests)=mock_server_with_requests(vec![
        http_response(504,""),
        success(json!({"task":{"task_id":"echo","move_result":[{"status":0,"node":{"node_token":"first"}},{"status":-1,"status_msg":"denied"},{"status":1}]}})),
        success(json!({"task":{"move_result":[{"status":0},{"status":0}]}})),
        success(json!({"task":{"move_result":[{"status":0},{"status":1}]}})),
        success(json!({"task":{"move_result":[{"status":11}]}})),
        success(json!({"task":{"move_result":[]}})),
        success(json!({"task":{"move_result":[{"node":{"node_token":"no-status"}}]}})),
        success(json!({"task":{"move_wiki_to_docs_result":{"status":0}}})),
    ]).await;
    let client = client_for(addr);
    let tasks = client.wiki_v2().task;
    let option = tenant();
    let read = || tasks.get_move_docs_to_wiki("job/part", &option);
    let mixed = read().await.unwrap().data.unwrap().task;
    assert_eq!(mixed.state(), WikiTaskState::Failed);
    assert_eq!(mixed.task_id.as_deref(), Some("echo"));
    assert_eq!(mixed.move_result.len(), 3);
    assert_eq!(
        mixed.move_result[0]
            .node
            .as_ref()
            .unwrap()
            .node_token
            .as_deref(),
        Some("first")
    );
    assert_eq!(mixed.move_result[1].status_msg.as_deref(), Some("denied"));
    assert_eq!(mixed.move_result[2].status, 1);
    for state in [
        WikiTaskState::Succeeded,
        WikiTaskState::Processing,
        WikiTaskState::Unknown,
        WikiTaskState::Unknown,
    ] {
        let task = read().await.unwrap().data.unwrap().task;
        assert_eq!(task.state(), state);
        assert!(task.task_id.is_none());
    }
    assert!(read().await.is_err());
    assert!(read().await.is_err());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 8);
    for request in requests.iter() {
        check(
            request,
            "GET /open-apis/wiki/v2/tasks/job%2Fpart?task_type=move",
            "tenant",
            None,
        );
    }
    server.abort();
}
