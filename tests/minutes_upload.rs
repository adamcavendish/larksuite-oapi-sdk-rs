mod common;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_requests, success,
};
use larksuite_oapi_sdk_rs::service::go_compatibility::GoCompatibilityEndpoint;
use larksuite_oapi_sdk_rs::service::minutes::{
    ClipRange, GetTranscriptQuery, MinuteMediaData, MinuteStatisticsData, MinutesInfoData,
    RequestedPermission, SearchMinutesQuery, TodoOperation, UploadMinutesRespData, WordReplacement,
};
use larksuite_oapi_sdk_rs::service::vc::{
    MeetingRecording, ParticipantMeetingEvent, RecordingEvent,
};
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, LarkClient, LarkError, ReqBody, RequestOption,
};
use serde_json::{Value, json};

fn client(addr: std::net::SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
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

#[tokio::test]
async fn upload_uses_only_the_drive_file_token_and_keeps_the_complete_link() {
    let link = "https://sample.feishu.cn/minutes/obcn123/?from=upload#start";
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"minute_url":link})),
        success(json!({"minutes":{"minutes_token":"obcn123","topic":"Review"}})),
    ])
    .await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let data = minutes
        .upload("boxcn123456", &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.minute_url.as_deref(), Some(link));
    let token = data.minute_token().unwrap();
    assert_eq!(token, "obcn123");
    assert_eq!(requests.lock().unwrap().len(), 1);

    let info = minutes
        .get(&token, None, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(info.minutes.unwrap().topic.as_deref(), Some("Review"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "POST /open-apis/minutes/v1/minutes/upload",
        "user",
        Some(json!({"file_token":"boxcn123456"})),
    );
    assert!(requests[0].contains("content-type: application/json"));
    check(
        &requests[1],
        "GET /open-apis/minutes/v1/minutes/obcn123",
        "user",
        None,
    );
    server.abort();
}

#[test]
fn token_extraction_is_optional_and_uses_only_the_minutes_path_segment() {
    for (link, expected) in [
        (
            "https://example.larksuite.com/minutes/obcn123",
            Some("obcn123"),
        ),
        ("https://example.com/site/minutes/abc%31?x=1", Some("abc1")),
        (
            "https://example.com/minutes/abc123/more#section",
            Some("abc123"),
        ),
        (
            "https://example.com/minutes/abc123/?share=yes#time",
            Some("abc123"),
        ),
        ("https://example.com/docx/abc?next=/minutes/obcn123", None),
        ("https://example.com/minutes/", None),
        ("https://example.com/minutes//abc", None),
        ("https://example.com/minutes/a%2Fb", None),
        ("https://example.com/minutes/a%3Fb", None),
        ("ftp://example.com/minutes/obcn123", None),
        ("://bad", None),
    ] {
        let data: UploadMinutesRespData =
            serde_json::from_value(json!({"minute_url":link})).unwrap();
        assert_eq!(data.minute_token().as_deref(), expected, "{link}");
        assert_eq!(data.minute_url.as_deref(), Some(link));
        let recording: MeetingRecording = serde_json::from_value(json!({"url":link})).unwrap();
        assert_eq!(recording.minute_token().as_deref(), expected, "{link}");
        assert_eq!(recording.url.as_deref(), Some(link));
    }
    assert_eq!(UploadMinutesRespData::default().minute_token(), None);
}

async fn assert_user_operations_rejected(sdk: &LarkClient, option: &RequestOption) {
    let minutes = sdk.minutes().minutes;
    let transcript = sdk.minutes().transcript;
    for err in [
        minutes.subscribe_generated(option).await.unwrap_err(),
        minutes.unsubscribe_generated(option).await.unwrap_err(),
        sdk.vc()
            .note()
            .subscribe_generated(option)
            .await
            .unwrap_err(),
        sdk.vc()
            .note()
            .unsubscribe_generated(option)
            .await
            .unwrap_err(),
        sdk.vc()
            .meeting
            .subscribe(ParticipantMeetingEvent::Joined, option)
            .await
            .unwrap_err(),
        sdk.vc()
            .meeting
            .unsubscribe(ParticipantMeetingEvent::Joined, option)
            .await
            .unwrap_err(),
        sdk.vc()
            .recording()
            .subscribe(RecordingEvent::Started, option)
            .await
            .unwrap_err(),
        sdk.vc()
            .recording()
            .unsubscribe(RecordingEvent::Started, option)
            .await
            .unwrap_err(),
        transcript
            .list_speakers("obcn123", option)
            .await
            .unwrap_err(),
        transcript
            .replace_speaker("obcn123", "id", "ou_user", option)
            .await
            .unwrap_err(),
        transcript
            .replace_words("obcn123", &[WordReplacement::new("a", "b")], option)
            .await
            .unwrap_err(),
        minutes.upload("boxcn123456", option).await.unwrap_err(),
        minutes
            .update_topic("obcn123", "Title", option)
            .await
            .unwrap_err(),
        minutes
            .replace_summary("obcn123", "Summary", option)
            .await
            .unwrap_err(),
        minutes
            .edit_todos(
                "obcn123",
                &[TodoOperation::Delete { todo_id: "42" }],
                option,
            )
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(err, LarkError::IllegalParam(_)));
    }
}

#[tokio::test]
async fn minutes_operations_reject_invalid_input_and_credential_overrides_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    for file in [
        "",
        "  ",
        "..",
        "private/../file",
        "private?file",
        "private#file",
        "private%2Ffile",
        "private\nfile",
    ] {
        let err = minutes
            .artifacts(file, &RequestOption::default())
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::IllegalParam(_)));
        assert!(!format!("{err} {err:?}").contains("private"));
        let err = minutes.upload(file, &user()).await.unwrap_err();
        assert!(matches!(err, LarkError::IllegalParam(_)));
        assert!(!format!("{err:?}").contains("private"));
        let err = minutes
            .apply_permission(file, RequestedPermission::View, &RequestOption::default())
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::IllegalParam(_)));
        assert!(!format!("{err} {err:?}").contains("private"));
    }
    for token in [
        ".",
        "a/b",
        "a\\b",
        "a b",
        "a\u{202e}b",
        "https://example.com/minutes/abc",
    ] {
        assert!(matches!(
            minutes
                .apply_permission(token, RequestedPermission::Edit, &user())
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for (token, text) in [
        ("", "private-text"),
        ("..", "private-text"),
        ("private/token", "text"),
        ("private%2Ftoken", "text"),
        ("private?token", "text"),
        ("private-token", ""),
        ("private-token", " \n\t　"),
    ] {
        for err in [
            minutes
                .update_topic(token, text, &user())
                .await
                .unwrap_err(),
            minutes
                .replace_summary(token, text, &user())
                .await
                .unwrap_err(),
            minutes
                .edit_todos(
                    token,
                    &[TodoOperation::Add {
                        content: text,
                        is_done: false,
                    }],
                    &user(),
                )
                .await
                .unwrap_err(),
        ] {
            assert!(matches!(err, LarkError::IllegalParam(_)));
            assert!(!format!("{err} {err:?}").contains("private"));
        }
    }
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    // User-only operations require an explicit user token even with managed credentials.
    for option in [
        RequestOption::default(),
        RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..Default::default()
        },
        RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..user()
        },
    ] {
        assert_user_operations_rejected(&sdk, &option).await;
    }
    let override_client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    let manual = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    for (client, option) in [
        (&manual, RequestOption::default()),
        (&override_client, user()),
        (
            &sdk,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..Default::default()
            },
        ),
        (
            &sdk,
            RequestOption {
                tenant_access_token: Some(" ".into()),
                ..Default::default()
            },
        ),
        (
            &sdk,
            RequestOption {
                app_access_token: Some("app".into()),
                ..Default::default()
            },
        ),
        (
            &sdk,
            RequestOption {
                file_download: true,
                ..user()
            },
        ),
        (
            &sdk,
            RequestOption {
                headers: Some(headers),
                ..user()
            },
        ),
    ] {
        let minutes = client.minutes().minutes;
        assert_user_operations_rejected(client, &option).await;
        assert!(matches!(
            minutes
                .search(&SearchMinutesQuery::new().query("weekly"), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            minutes.artifacts("obcn123", &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            minutes
                .apply_permission("obcn123", RequestedPermission::View, &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn upload_never_replays_a_transcription_and_preserves_gateway_diagnostics() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(
            429,
            "X-Request-Id: safe-id\r\n",
            r#"{"code":321,"msg":"private-limit"}"#,
        ),
        http_response(504, ""),
        http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
        http_response(
            200,
            r#"{"code":99991663,"msg":"private-expired","data":"invalid"}"#,
        ),
    ])
    .await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let option = user();
    let upload = || minutes.upload("boxcn123456", &option);
    let err = upload().await.unwrap_err();
    assert!(!format!("{err:?}").contains("private-"));
    assert!(
        err.status() == Some(429) && err.log_id() == Some("safe-id") && err.api_code() == Some(321)
    );
    assert!(matches!(
        upload().await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    assert!(matches!(
        upload().await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. }
        ))
    ));
    assert!(matches!(upload().await, Err(LarkError::Api(e)) if e.code == 99991663));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for request in requests.iter() {
        check(
            request,
            "POST /open-apis/minutes/v1/minutes/upload",
            "user",
            Some(json!({"file_token":"boxcn123456"})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn detail_reads_keep_retries_and_redact_errors_even_for_a_token_named_upload() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response(200, r#"{"code":123,"msg":"minute unavailable"}"#),
    ])
    .await;
    let sdk = client(addr);
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let err = sdk
        .minutes()
        .minutes
        .get("upload", None, &tenant)
        .await
        .unwrap_err();
    assert!(
        matches!(err, LarkError::Api(e) if e.code == 123 && !e.msg.contains("minute unavailable"))
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    for request in requests.iter() {
        check(
            request,
            "GET /open-apis/minutes/v1/minutes/upload",
            "tenant",
            None,
        );
    }
    server.abort();
}

fn capture_logs(logs: &'static std::sync::Mutex<Vec<u8>>) -> tracing::subscriber::DefaultGuard {
    use tracing_subscriber::fmt::MakeWriter;
    tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || logs.make_writer())
            .finish(),
    )
}

#[tokio::test]
async fn transcript_downloads_preserve_files_and_optional_query_fields() {
    let srt = "1\r\n00:00:00,000 --> 00:00:02,000\r\n会议开始\r\n\r\n";
    let txt = r#"{"code":123,"msg":"quoted text"}"#;
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(
            200,
            "Content-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"notes.srt\"\r\n",
            srt,
        ),
        http_response_with_headers(200, "Content-Type: text/plain; charset=utf-8\r\n", txt),
        http_response_with_headers(200, "", "default\n"),
    ]).await;
    let sdk = client(addr);
    let transcript = sdk.minutes().transcript;
    let query = GetTranscriptQuery::new("文")
        .file_format("srt")
        .need_speaker(false)
        .need_timestamp(true);
    let file = transcript.download_by_query(&query, &user()).await.unwrap();
    assert_eq!(file.data, srt.as_bytes());
    assert_eq!(file.api_resp.raw_body, file.data);
    assert_eq!(file.file_name.as_deref(), Some("notes.srt"));

    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let query = GetTranscriptQuery::new("obcn123");
    let file = transcript
        .download_by_query(&query.file_format("txt").need_timestamp(false), &tenant)
        .await
        .unwrap();
    assert_eq!(file.data, txt.as_bytes());
    assert_eq!(file.file_name, None);
    let file = transcript.download_by_query(&query, &user()).await.unwrap();
    assert_eq!(file.data, b"default\n");

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/minutes/v1/minutes/%E6%96%87/transcript?file_format=srt&need_speaker=false&need_timestamp=true",
        "user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/minutes/v1/minutes/obcn123/transcript?file_format=txt&need_timestamp=false",
        "tenant",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/minutes/v1/minutes/obcn123/transcript",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn transcript_downloads_validate_tokens_and_authorization_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let transcript = sdk.minutes().transcript;
    for token in [
        "",
        "..",
        "private/token",
        "private%2Ftoken",
        "private?token",
    ] {
        let err = transcript
            .download_by_query(&GetTranscriptQuery::new(token), &RequestOption::default())
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::IllegalParam(_)));
        assert!(!format!("{err:?} {err}").contains("private"));
    }
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    for option in [
        RequestOption {
            headers: Some(headers),
            ..user()
        },
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            transcript
                .download_by_query(&GetTranscriptQuery::new("obcn123"), &option)
                .await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn transcript_downloads_redact_content_and_reject_error_responses() {
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let rejected = r#"{"code":2091005,"msg":"private-echo","error":{"log_id":"body-id"}}"#;
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(200, "Content-Type: text/plain\r\nContent-Disposition: attachment; filename=private-file.txt\r\n", "private-transcript"),
        http_response_with_headers(403, "X-Request-Id: request-id\r\n", rejected),
        http_response_with_headers(200, "Content-Type: application/json; charset=utf-8\r\n", rejected),
        http_response_with_headers(404, "X-Tt-Logid: status-id\r\n", "private-error"),
        http_response_with_headers(206, "", "private-partial"),
        http_response(403, rejected),
        http_response(200, r#"{"code":123,"msg":"neighbor"}"#),
    ]).await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let transcript = sdk.minutes().transcript;
    let query = GetTranscriptQuery::new("private-token");
    let option = RequestOption {
        file_download: true,
        ..user()
    };
    let download = || transcript.download_by_query(&query, &option);
    assert_eq!(download().await.unwrap().data, b"private-transcript");
    let check_error = |err: LarkError, id: &str| {
        assert!(!format!("{err:?} {err}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected a platform error")
        };
        assert_eq!(e.code, 2091005);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some(id));
    };
    check_error(download().await.unwrap_err(), "request-id");
    check_error(download().await.unwrap_err(), "body-id");
    let missing = download().await.unwrap_err();
    assert!(matches!(missing, LarkError::Transport(_)));
    assert!(missing.to_string().contains("status-id"));
    assert!(!format!("{missing:?} {missing}").contains("private-"));
    assert!(matches!(download().await, Err(LarkError::Transport(_))));
    let raw = ApiReq::new(
        http::Method::GET,
        "/gateway/open-apis/minutes/v1/minutes/./private-extra/%2e%2e/private-token/transcript/?x=private-query",
    );
    let err = sdk
        .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &user())
        .await
        .unwrap_err();
    check_error(err, "body-id");
    drop(guard);
    let err = sdk
        .minutes()
        .participant
        .list("obcn123", None, None, None, &user())
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.msg == "neighbor"));
    assert_eq!(requests.lock().unwrap().len(), 7);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("/open-apis/minutes/v1/minutes/:minute_token/transcript"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn upload_masks_typed_and_raw_payloads_and_retains_quota_code_and_log_id() {
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let _guard = capture_logs(&LOGS);
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"minute_url":"https://example.com/private-link"})),
        success(json!({"minute_url":{"private-value":true}})),
        http_response_with_headers(
            200,
            "Content-Type: application/json\r\nX-Tt-Logid: quota-id\r\n",
            r#"{"code":2091008,"msg":"private-file","error":{"message":"private-detail"},"data":"invalid"}"#,
        ),
    ])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = user();
    let minutes = sdk.minutes().minutes;
    let result = minutes
        .upload("private-file", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(
        result.minute_url.as_deref(),
        Some("https://example.com/private-link")
    );
    assert!(result.minute_token().is_none());
    let malformed = minutes.upload("private-file", &option).await.unwrap_err();
    assert!(matches!(malformed, LarkError::Transport(_)));
    assert!(!format!("{malformed:?}").contains("private-"));
    let mut req = ApiReq::new(
        http::Method::POST,
        "/open-apis/minutes/v1/minutes/private-path/%2e%2e/upload/?x=private-query",
    );
    req.body = Some(ReqBody::json(&json!({"file_token":"private-file"})).unwrap());
    for err in [
        minutes.upload("private-file", &option).await.unwrap_err(),
        sdk.raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &option)
            .await
            .unwrap_err(),
    ] {
        assert!(!format!("{err:?}").contains("private-"));
        let LarkError::Api(err) = err else {
            panic!("expected quota error")
        };
        assert_eq!(err.code, 2091008);
        assert_eq!(err.error.unwrap().log_id.as_deref(), Some("quota-id"));
    }
    {
        let logs = LOGS.lock().unwrap();
        let logs = String::from_utf8_lossy(&logs);
        assert_eq!(logs.matches("lark.request method=").count(), 4);
        assert!(logs.contains("/open-apis/minutes/v1/minutes/upload"));
        assert!(!logs.contains("private-"));
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(
        requests
            .iter()
            .all(|request| request.contains("private-file"))
    );
    server.abort();
}

#[tokio::test]
async fn permission_requests_send_only_the_permission_for_the_selected_identity() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({})),
        http_response(200, r#"{"code":0}"#),
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        success(json!({})),
    ])
    .await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    for (token, perm, option) in [
        (
            "obcn123",
            RequestedPermission::View,
            RequestOption {
                tenant_access_token: Some("unused".into()),
                ..user()
            },
        ),
        ("文", RequestedPermission::Edit, tenant),
        (
            "obcn123",
            RequestedPermission::Edit,
            RequestOption::default(),
        ),
    ] {
        let response = minutes
            .apply_permission(token, perm, &option)
            .await
            .unwrap();
        assert!(response.success());
    }
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    let path = "POST /open-apis/minutes/v1/minutes/obcn123/permissions/apply";
    check(&requests[0], path, "user", Some(json!({"perm":"view"})));
    check(
        &requests[1],
        "POST /open-apis/minutes/v1/minutes/%E6%96%87/permissions/apply",
        "tenant",
        Some(json!({"perm":"edit"})),
    );
    assert!(requests[2].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    check(&requests[3], path, "managed", Some(json!({"perm":"edit"})));
    server.abort();
}

#[tokio::test]
async fn permission_requests_never_replay_or_switch_identity_after_rejection() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
        http_response_with_headers(
            429,
            "X-Request-Id: safe-id\r\n",
            r#"{"code":321,"msg":"private-echo"}"#,
        ),
        http_response(200, r#"{"code":99991663,"msg":"private-expired"}"#),
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"managed","expire":7200}"#,
        ),
        http_response(200, r#"{"code":99991663,"msg":"private-expired"}"#),
    ])
    .await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let option = user();
    let apply = || minutes.apply_permission("private-token", RequestedPermission::View, &option);
    assert!(matches!(
        apply().await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    assert!(matches!(
        apply().await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. }
        ))
    ));
    let err = apply().await.unwrap_err();
    assert!(!format!("{err} {err:?}").contains("private-"));
    assert!(
        err.status() == Some(429) && err.log_id() == Some("safe-id") && err.api_code() == Some(321)
    );
    assert!(matches!(apply().await, Err(LarkError::Api(e)) if e.code == 99991663));
    let managed = minutes
        .apply_permission(
            "private-token",
            RequestedPermission::View,
            &RequestOption::default(),
        )
        .await;
    assert!(matches!(managed, Err(LarkError::Api(e)) if e.code == 99991663));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 6);
    assert!(requests[4].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    let target = "POST /open-apis/minutes/v1/minutes/private-token/permissions/apply";
    for request in &requests[..4] {
        check(request, target, "user", Some(json!({"perm":"view"})));
    }
    check(
        &requests[5],
        target,
        "managed",
        Some(json!({"perm":"view"})),
    );
    server.abort();
}

#[tokio::test]
async fn permission_requests_hide_typed_and_raw_targets_and_preserve_platform_errors() {
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let rejected = |status| {
        http_response_with_headers(
            status,
            "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
            r#"{"code":123,"msg":"private-echo","error":{"message":"private-detail"},"data":"private-data"}"#,
        )
    };
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"note":"private-response"})),
        rejected(403),
        rejected(200),
    ])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let minutes = sdk.minutes().minutes;
    let option = user();
    let apply = || minutes.apply_permission("private-token", RequestedPermission::Edit, &option);
    apply().await.unwrap();
    let mut raw = ApiReq::new(
        http::Method::POST,
        "/gateway/open-apis/minutes/v1/minutes/private-raw/./extra/%2e%2e/permissions/apply/?x=private-query",
    );
    raw.body = Some(ReqBody::json(&json!({"perm":"private-body"})).unwrap());
    for err in [
        apply().await.unwrap_err(),
        sdk.raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &option)
            .await
            .unwrap_err(),
    ] {
        assert!(!format!("{err} {err:?}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected platform error")
        };
        assert_eq!(e.code, 123);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    drop(guard);
    // A GET here reads a recording whose token happens to be "search".
    let other = ApiReq::new(http::Method::GET, "/open-apis/minutes/v1/minutes/search");
    let err = sdk
        .raw_request_typed_with_token::<Value>(other, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.code == 123 && !e.msg.contains("private-echo")));
    assert_eq!(requests.lock().unwrap().len(), 4);
    let logs = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&logs);
    assert_eq!(logs.matches("lark.request method=POST").count(), 3);
    assert!(logs.contains("/open-apis/minutes/v1/minutes/:minute_token/permissions/apply"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn edits_send_only_the_selected_field_and_preserve_whitespace() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0}"#),
        success(json!({})),
    ])
    .await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let topic = "  发布计划  ";
    let summary = "  # Decisions\n\n- Ship **today**\n  - Notify QA  \n";
    let option = user();
    assert!(
        minutes
            .update_topic("文", topic, &option)
            .await
            .unwrap()
            .success()
    );
    assert!(
        minutes
            .replace_summary("文", summary, &option)
            .await
            .unwrap()
            .success()
    );

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "PATCH /open-apis/minutes/v1/minutes/%E6%96%87",
        "user",
        Some(json!({"topic": topic})),
    );
    check(
        &requests[1],
        "PUT /open-apis/minutes/v1/minutes/%E6%96%87/summary",
        "user",
        Some(json!({"summary": summary})),
    );
    server.abort();
}

#[tokio::test]
async fn todo_edits_preserve_order_fields_and_explicit_false_in_one_request() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![http_response(200, r#"{"code":0}"#)]).await;
    let sdk = client(addr);
    let operations = [
        TodoOperation::Update {
            todo_id: "099",
            content: "重新核对",
            is_done: false,
        },
        TodoOperation::Delete { todo_id: "88" },
        TodoOperation::Add {
            content: "  Send notes\n",
            is_done: false,
        },
        TodoOperation::Update {
            todo_id: "77",
            content: "Reviewed",
            is_done: true,
        },
    ];
    let response = sdk
        .minutes()
        .minutes
        .edit_todos("文", &operations, &user())
        .await
        .unwrap();
    assert!(response.success());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "POST /open-apis/minutes/v1/minutes/%E6%96%87/todo",
        "user",
        Some(json!({"todo_items": [
            {"operation":"update","todo_id":"099","content":"重新核对","is_done":false},
            {"operation":"delete","todo_id":"88"},
            {"operation":"add","content":"  Send notes\n","is_done":false},
            {"operation":"update","todo_id":"77","content":"Reviewed","is_done":true}
        ]})),
    );
    server.abort();
}

#[tokio::test]
async fn todo_edits_reject_empty_and_invalid_batches_before_sending_any_item() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let option = user();
    assert!(matches!(
        minutes.edit_todos("obcn123", &[], &option).await,
        Err(LarkError::IllegalParam(_))
    ));
    let first = TodoOperation::Add {
        content: "private-first",
        is_done: false,
    };
    for (invalid, field) in [
        (
            TodoOperation::Add {
                content: "　",
                is_done: true,
            },
            "content",
        ),
        (
            TodoOperation::Update {
                todo_id: "private-id",
                content: "\n",
                is_done: false,
            },
            "content",
        ),
        (
            TodoOperation::Update {
                todo_id: "",
                content: "private-text",
                is_done: true,
            },
            "todo_id",
        ),
        (TodoOperation::Delete { todo_id: " \t" }, "todo_id"),
    ] {
        let err = minutes
            .edit_todos("private-token", &[first, invalid], &option)
            .await
            .unwrap_err();
        assert!(!format!("{err} {err:?}").contains("private-"));
        assert!(
            matches!(err, LarkError::IllegalParam(msg) if msg.field == "todo_items" && msg.requirement.contains(&format!("todo_items[1].{field}")))
        );
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn edits_never_replay_after_timeout_redirect_or_token_rejection() {
    let responses = [
        http_response(504, ""),
        http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"expired"}"#),
    ]
    .into_iter()
    .flat_map(|response| std::iter::repeat_n(response, 5))
    .collect();
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let option = user();
    let transcript = sdk.minutes().transcript;
    let edit_errors = async || {
        let operations = [TodoOperation::Add {
            content: "Review",
            is_done: false,
        }];
        [
            transcript
                .replace_speaker("obcn123", "id", "ou_user", &option)
                .await
                .unwrap_err(),
            transcript
                .replace_words("obcn123", &[WordReplacement::new("a", "b")], &option)
                .await
                .unwrap_err(),
            minutes
                .update_topic("obcn123", "Title", &option)
                .await
                .unwrap_err(),
            minutes
                .replace_summary("obcn123", "Summary", &option)
                .await
                .unwrap_err(),
            minutes
                .edit_todos("obcn123", &operations, &option)
                .await
                .unwrap_err(),
        ]
    };
    for err in edit_errors().await {
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. })
        ));
    }
    for err in edit_errors().await {
        assert!(matches!(
            err,
            LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. })
        ));
    }
    for err in edit_errors().await {
        assert!(matches!(err, LarkError::Api(e) if e.code == 99991663));
    }
    assert_eq!(requests.lock().unwrap().len(), 15);
    server.abort();
}

#[tokio::test]
async fn edits_redact_typed_and_raw_content_and_keep_platform_diagnostics() {
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let rejected = |status, code| {
        http_response_with_headers(
            status,
            "Content-Type: application/json\r\nX-Request-Id: safe-id\r\n",
            &json!({"code":code,"msg":"private-echo","error":{"message":"private-text"}})
                .to_string(),
        )
    };
    let (addr, server, requests) = mock_server_with_requests(vec![
        rejected(403, 2091005),
        rejected(200, 2091008),
        rejected(403, 2091005),
        rejected(200, 2091005),
        rejected(403, 2091008),
        rejected(200, 2091008),
        rejected(429, 2091008),
        http_response(200, "private-invalid"),
        http_response(200, r#"{"code":123,"msg":"read-error"}"#),
    ])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let minutes = sdk.minutes().minutes;
    let option = user();
    let title = || minutes.update_topic("private-token", "private-topic", &option);
    let summary = || minutes.replace_summary("private-token", "private-summary", &option);
    let check_error = |err: LarkError, code| {
        assert!(!format!("{err:?} {err}").contains("private-"));
        let LarkError::Api(e) = err else {
            panic!("expected a platform error")
        };
        assert_eq!(e.code, code);
        assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
    };
    check_error(title().await.unwrap_err(), 2091005);
    check_error(summary().await.unwrap_err(), 2091008);
    let operations = [TodoOperation::Update {
        todo_id: "private-id",
        content: "private-content",
        is_done: false,
    }];
    check_error(
        minutes
            .edit_todos("private-token", &operations, &option)
            .await
            .unwrap_err(),
        2091005,
    );
    for (method, path, code) in [
        (
            http::Method::PATCH,
            "/gateway/open-apis/minutes/v1/minutes/./private-token/",
            2091005,
        ),
        (
            http::Method::PUT,
            "/gateway/open-apis/minutes/v1/minutes/private-extra/%2e%2e/open-apis/summary?x=private-query",
            2091008,
        ),
        (
            http::Method::POST,
            "/gateway/open-apis/minutes/v1/minutes/./private-extra/%2e%2e/private-token/todo/?x=private-query",
            2091008,
        ),
    ] {
        let mut raw = ApiReq::new(method, path);
        raw.body = Some(ReqBody::json(&json!({"text":"private-body"})).unwrap());
        let err = sdk
            .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        check_error(err, code);
    }
    let limited = summary().await.unwrap_err();
    assert!(!format!("{limited:?} {limited}").contains("private-"));
    assert!(
        limited.status() == Some(429)
            && limited.log_id() == Some("safe-id")
            && limited.api_code() == Some(2091008)
    );
    let malformed = title().await.unwrap_err();
    assert!(!format!("{malformed:?} {malformed}").contains("private-"));
    assert!(matches!(malformed, LarkError::Transport(_)));
    drop(guard);
    let err = minutes.get("obcn123", None, &option).await.unwrap_err();
    assert!(matches!(err, LarkError::Api(e) if e.code == 123 && !e.msg.contains("read-error")));
    assert_eq!(requests.lock().unwrap().len(), 9);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("method=PATCH"));
    assert!(logs.contains("method=PUT"));
    assert!(logs.contains("/open-apis/minutes/v1/minutes/:minute_token/summary"));
    assert!(logs.contains("/open-apis/minutes/v1/minutes/:minute_token/todo"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn transcript_speakers_keep_distinct_ids_and_replacement_uses_only_the_selected_id() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"speakers":[
            {"speaker_id":"first", "name":"同名"},
            {"speaker_id":"second+/=", "name":"同名"}
        ]})),
        http_response(200, r#"{"code":0}"#),
    ])
    .await;
    let sdk = client(addr);
    let transcript = sdk.minutes().transcript;
    let speakers = transcript
        .list_speakers("文", &user())
        .await
        .unwrap()
        .data
        .unwrap()
        .speakers
        .unwrap();
    assert_eq!(speakers.len(), 2);
    assert_eq!(speakers[0].name.as_deref(), Some("同名"));
    assert_eq!(speakers[0].name, speakers[1].name);
    assert!(
        transcript
            .replace_speaker("文", &speakers[1].speaker_id, "ou_new", &user())
            .await
            .unwrap()
            .success()
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "GET /open-apis/minutes/v1/minutes/%E6%96%87/transcript/speakerlist",
        "user",
        None,
    );
    check(
        &requests[1],
        "PUT /open-apis/minutes/v1/minutes/%E6%96%87/transcript/speaker?user_id_type=open_id",
        "user",
        Some(json!({"from_speaker_id":"second+/=", "to_user_id":"ou_new"})),
    );
    server.abort();
}

#[tokio::test]
async fn transcript_words_preserve_target_text_and_partial_outcomes_in_server_order() {
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"replace_word_counts":[
            {"source_word":"Foo", "replace_count":0},
            {"source_word":"foo", "replace_count":"2"},
            {"source_word":"absent"}
        ]}))])
        .await;
    let edits = [
        WordReplacement::new(" foo ", "  替换\n"),
        WordReplacement::new("Foo", ""),
        WordReplacement::new("absent", "other"),
        WordReplacement::new("omitted", "new"),
    ];
    let response = client(addr)
        .minutes()
        .transcript
        .replace_words("文", &edits, &user())
        .await
        .unwrap();
    let counts = response.data.unwrap().replace_word_counts.unwrap();
    assert_eq!(
        counts
            .iter()
            .map(|c| (c.source_word.as_str(), c.replace_count))
            .collect::<Vec<_>>(),
        [("Foo", Some(0)), ("foo", Some(2)), ("absent", None)]
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "PUT /open-apis/minutes/v1/minutes/%E6%96%87/transcript/word",
        "user",
        Some(json!({"minute_token":"文","replace_words":[
            {"source_word":"foo","target_word":"  替换\n"},
            {"source_word":"Foo","target_word":""},
            {"source_word":"absent","target_word":"other"},
            {"source_word":"omitted","target_word":"new"}
        ]})),
    );
    server.abort();
}

#[tokio::test]
async fn transcript_word_counts_distinguish_missing_empty_zero_and_invalid_results() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0}"#),
        success(json!({})),
        success(json!({"replace_word_counts":null})),
        success(json!({"replace_word_counts":[]})),
        success(json!({"replace_word_counts":[{"source_word":"x","replace_count":"0"}]})),
        success(
            json!({"replace_word_counts":[{"source_word":"x","replace_count":"private-invalid"}]}),
        ),
    ])
    .await;
    let sdk = client(addr);
    let transcript = sdk.minutes().transcript;
    let edits = [WordReplacement::new("x", "y")];
    let option = user();
    let replace = || transcript.replace_words("minute", &edits, &option);
    for _ in 0..3 {
        assert!(
            replace()
                .await
                .unwrap()
                .data
                .and_then(|data| data.replace_word_counts)
                .is_none()
        );
    }
    let counts = async || {
        replace()
            .await
            .unwrap()
            .data
            .unwrap()
            .replace_word_counts
            .unwrap()
    };
    assert!(counts().await.is_empty());
    assert_eq!(counts().await[0].replace_count, Some(0));
    let err = replace().await.unwrap_err();
    assert!(!format!("{err:?} {err}").contains("private-"));
    assert_eq!(requests.lock().unwrap().len(), 6);
    server.abort();
}

#[tokio::test]
async fn invalid_transcript_edits_fail_before_io_without_echoing_content() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let transcript = sdk.minutes().transcript;
    let option = user();
    let word = WordReplacement::new("private-source", "private-target");
    let check_invalid = |err: LarkError| {
        assert!(matches!(err, LarkError::IllegalParam(_)));
        assert!(!format!("{err:?} {err}").contains("private-"));
    };
    for token in ["", "..", "private/token", "private%2Ftoken"] {
        check_invalid(transcript.list_speakers(token, &option).await.unwrap_err());
        check_invalid(
            transcript
                .replace_speaker(token, "id", "ou_user", &option)
                .await
                .unwrap_err(),
        );
        check_invalid(
            transcript
                .replace_words(token, &[word], &option)
                .await
                .unwrap_err(),
        );
    }
    for (source, target) in [
        ("  ", "ou_user"),
        ("id", "private-user"),
        ("id", "ou_"),
        ("id", "ou_private user"),
    ] {
        check_invalid(
            transcript
                .replace_speaker("minute", source, target, &option)
                .await
                .unwrap_err(),
        );
    }
    for edits in [
        &[][..],
        &[word, WordReplacement::new("  ", "x")],
        &[word, WordReplacement::new(" private-source ", "x")],
    ] {
        check_invalid(
            transcript
                .replace_words("minute", edits, &option)
                .await
                .unwrap_err(),
        );
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn transcript_operations_redact_typed_and_raw_diagnostics() {
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let responses = [(403, 2091005), (200, 2091001), (200, 2091110)]
        .into_iter()
        .flat_map(|(status, code)| {
            let response = http_response_with_headers(
                status,
                "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
                &json!({"code":code,"msg":"private-echo","data":"private-text"}).to_string(),
            );
            [response.clone(), response]
        })
        .collect();
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let transcript = sdk.minutes().transcript;
    let option = user();
    for (method, action, code) in [
        (http::Method::GET, "speakerlist", 2091005),
        (http::Method::PUT, "speaker", 2091001),
        (http::Method::PUT, "word", 2091110),
    ] {
        let typed = match action {
            "speakerlist" => transcript
                .list_speakers("private-token", &option)
                .await
                .unwrap_err(),
            "speaker" => transcript
                .replace_speaker("private-token", "private-id", "ou_private-user", &option)
                .await
                .unwrap_err(),
            _ => transcript
                .replace_words(
                    "private-token",
                    &[WordReplacement::new("private-source", "private-target")],
                    &option,
                )
                .await
                .unwrap_err(),
        };
        let path = format!(
            "/gateway/open-apis/minutes/v1/minutes/./private-extra/%2e%2e/private-token/transcript/{action}/?x=private-query"
        );
        let mut raw = ApiReq::new(method, path);
        if raw.http_method == http::Method::PUT {
            raw.body = Some(ReqBody::json(&json!({"text":"private-body"})).unwrap());
        }
        let raw = sdk
            .raw_request_typed_with_token::<Value>(raw, AccessTokenType::User, &option)
            .await
            .unwrap_err();
        for err in [typed, raw] {
            assert!(!format!("{err:?} {err}").contains("private-"));
            let LarkError::Api(e) = err else {
                panic!("expected platform error")
            };
            assert_eq!(e.code, code);
            assert_eq!(e.error.unwrap().log_id.as_deref(), Some("safe-id"));
        }
    }
    drop(guard);
    assert_eq!(requests.lock().unwrap().len(), 6);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    for action in ["speakerlist", "speaker", "word"] {
        assert!(logs.contains(&format!(
            "/open-apis/minutes/v1/minutes/:minute_token/transcript/{action}"
        )));
    }
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn artifacts_preserve_chapters_todos_and_absent_fields_for_both_identities() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({
            "summary":"## Meeting\n",
            "minute_chapters":[{"title":"Scope","start_ms":"0","stop_ms":"120000","summary_content":"**Decisions**"}],
            "minute_todos":[{"todo_id":"001","content":"Publish","assignees":["ou_b","ou_a"],"is_done":false,"operation":"future"}],
            "keywords":["release"],
            "transcript":"Speaker: Hi\n"
        })),
        success(json!({"minute_todos":[{}],"keywords":[],"transcript":null})),
    ]).await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let data = minutes
        .artifacts("obcn123", &user())
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.summary.as_deref(), Some("## Meeting\n"));
    assert_eq!(data.transcript.as_deref(), Some("Speaker: Hi\n"));
    assert_eq!(data.keywords.unwrap(), ["release"]);
    let chapters = data.minute_chapters.unwrap();
    assert_eq!(chapters[0].title.as_deref(), Some("Scope"));
    assert_eq!(chapters[0].start_ms.as_deref(), Some("0"));
    assert_eq!(chapters[0].stop_ms.as_deref(), Some("120000"));
    assert_eq!(
        chapters[0].summary_content.as_deref(),
        Some("**Decisions**")
    );
    let todos = data.minute_todos.unwrap();
    assert_eq!(todos[0].todo_id.as_deref(), Some("001"));
    assert_eq!(todos[0].content.as_deref(), Some("Publish"));
    assert_eq!(todos[0].assignees.as_ref().unwrap(), &["ou_b", "ou_a"]);
    assert_eq!(todos[0].is_done, Some(false));
    assert_eq!(todos[0].operation.as_deref(), Some("future"));

    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let partial = minutes
        .artifacts("文", &tenant)
        .await
        .unwrap()
        .data
        .unwrap();
    assert!(partial.summary.is_none());
    assert!(partial.transcript.is_none());
    assert!(partial.minute_chapters.is_none());
    assert!(partial.keywords.unwrap().is_empty());
    assert_eq!(partial.minute_todos.unwrap()[0].is_done, None);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    check(
        &requests[0],
        "GET /open-apis/minutes/v1/minutes/obcn123/artifacts",
        "user",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/minutes/v1/minutes/%E6%96%87/artifacts",
        "tenant",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn artifacts_return_processing_without_polling_and_redact_all_request_paths() {
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let failure = |status, code| {
        http_response_with_headers(
            status,
            "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
            &json!({"code":code,"msg":"private-echo","data":"private-text"}).to_string(),
        )
    };
    let (addr, server, requests) = mock_server_with_requests(vec![
        failure(200, 2091003),
        failure(403, 2091005),
        failure(403, 2091005),
        failure(403, 2091005),
        success(json!({"summary":"private-summary","minute_todos":"private-malformed"})),
        success(json!({"transcript":"private-transcript"})),
    ])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = user();
    let minutes = sdk.minutes().minutes;
    let processing = minutes
        .artifacts("private-token", &option)
        .await
        .unwrap_err();
    assert_eq!(requests.lock().unwrap().len(), 1);
    let denied = minutes
        .artifacts("private-token", &option)
        .await
        .unwrap_err();
    let bridge = sdk
        .go_compatibility()
        .request(
            GoCompatibilityEndpoint::GetMinutesV1MinutesByMinuteTokenArtifacts,
            [("minute_token", "private-token")],
            [] as [(&str, &str); 0],
            None,
            &option,
        )
        .await
        .unwrap_err();
    let req = ApiReq::new(
        http::Method::GET,
        "/gateway/open-apis/minutes/v1/minutes/./private-extra/%2e%2e/private-token/artifacts/?x=private-query",
    );
    let raw = sdk
        .raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    for (err, code) in [
        (processing, 2091003),
        (denied, 2091005),
        (bridge, 2091005),
        (raw, 2091005),
    ] {
        assert!(!format!("{err} {err:?}").contains("private-"));
        let LarkError::Api(api) = err else {
            panic!("expected platform error")
        };
        assert_eq!(api.code, code);
        assert_eq!(api.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let malformed = minutes
        .artifacts("private-token", &option)
        .await
        .unwrap_err();
    assert!(!format!("{malformed} {malformed:?}").contains("private-"));
    let data = minutes
        .artifacts("private-token", &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(data.transcript.as_deref(), Some("private-transcript"));
    drop(guard);
    assert_eq!(requests.lock().unwrap().len(), 6);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("/open-apis/minutes/v1/minutes/:minute_token/artifacts"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn search_keeps_filters_and_notices_across_empty_pages_and_resume() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"items":[], "has_more":true, "page_token":"resume", "notice":"partial"})),
        success(json!({
            "items":[{"token":"obcn123","display_info":"<h>Weekly</h>","meta_data":{
                "app_link":"https://example.com/minutes/obcn123","avatar":"cover","description":"Notes"
            }},{"token":"obcn456"}],
            "total":2,"has_more":false,"page_token":"ignored"
        })),
        success(json!({"summary":"Decisions"})),
    ]).await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let option = user();
    let query = SearchMinutesQuery::new()
        .owner_ids(&["ou_owner"])
        .participant_ids(&["ou_one", "ou_two"])
        .start_time("2026-12-23T08:00:00+08:00")
        .end_time("2026-12-23T01:00:00Z")
        .user_id_type("open_id")
        .page_size(30);
    let mut pages = minutes.search_pages(query.page_token("start"), &option);
    assert!(requests.lock().unwrap().is_empty());
    let first = pages.next().await.unwrap().unwrap().data.unwrap();
    assert!(first.items.as_ref().unwrap().is_empty());
    assert_eq!(first.notice.as_deref(), Some("partial"));
    assert_eq!(first.next_page_token(), Some("resume"));
    let resume = query.page_token(pages.next_page_token().unwrap());
    let mut resumed = minutes.search_pages(resume, &option);
    let last = resumed.next().await.unwrap().unwrap().data.unwrap();
    assert_eq!(last.total, Some(2));
    assert!(last.notice.is_none());
    assert_eq!(last.next_page_token(), None);
    assert!(resumed.next().await.unwrap().is_none());
    assert_eq!(requests.lock().unwrap().len(), 2);
    let items = last.items.unwrap();
    assert_eq!(items[0].display_info.as_deref(), Some("<h>Weekly</h>"));
    let meta = items[0].meta_data.as_ref().unwrap();
    assert_eq!(
        meta.app_link.as_deref(),
        Some("https://example.com/minutes/obcn123")
    );
    assert_eq!(meta.avatar.as_deref(), Some("cover"));
    assert_eq!(meta.description.as_deref(), Some("Notes"));
    assert!(items[1].meta_data.is_none());
    let token = items[0].token.as_deref().unwrap();
    let artifacts = minutes
        .artifacts(token, &option)
        .await
        .unwrap()
        .data
        .unwrap();
    assert_eq!(artifacts.summary.as_deref(), Some("Decisions"));

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    for (request, cursor) in requests.iter().zip(["start", "resume"]) {
        check(
            request,
            &format!(
                "POST /open-apis/minutes/v1/minutes/search?page_size=30&page_token={cursor}&user_id_type=open_id"
            ),
            "user",
            Some(json!({
                "sorter":"create_time_desc",
                "filter":{"owner_ids":["ou_owner"], "participant_ids":["ou_one","ou_two"],
                    "create_time":{"start_time":"2026-12-23T08:00:00+08:00","end_time":"2026-12-23T01:00:00Z"}}
            })),
        );
    }
    check(
        &requests[2],
        "GET /open-apis/minutes/v1/minutes/obcn123/artifacts",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn search_sends_one_page_for_keywords_or_one_sided_time_ranges() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"has_more":true,"page_token":"next","notice":"truncated"})),
        success(json!({})),
        success(json!({})),
    ])
    .await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let tenant = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let keyword = "会".repeat(50);
    let query = SearchMinutesQuery::new().query(&keyword).page_size(1);
    let data = minutes.search(&query, &tenant).await.unwrap().data.unwrap();
    assert_eq!(data.next_page_token(), Some("next"));
    assert_eq!(data.notice.as_deref(), Some("truncated"));
    assert_eq!(requests.lock().unwrap().len(), 1);
    let bound = "2026-12-23T00:00:00Z";
    minutes
        .search(&SearchMinutesQuery::new().start_time(bound), &tenant)
        .await
        .unwrap();
    minutes
        .search(
            &SearchMinutesQuery::new().end_time(bound).sorter("custom"),
            &tenant,
        )
        .await
        .unwrap();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    let target = "POST /open-apis/minutes/v1/minutes/search";
    check(
        &requests[0],
        &format!("{target}?page_size=1"),
        "tenant",
        Some(json!({"query":keyword,"sorter":"create_time_desc"})),
    );
    check(
        &requests[1],
        target,
        "tenant",
        Some(json!({"filter":{"create_time":{"start_time":bound}},"sorter":"create_time_desc"})),
    );
    check(
        &requests[2],
        target,
        "tenant",
        Some(json!({"filter":{"create_time":{"end_time":bound}},"sorter":"custom"})),
    );
    server.abort();
}

#[tokio::test]
async fn search_rejects_invalid_filters_and_ranges_before_token_lookup() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let base = SearchMinutesQuery::new().query("private-query");
    let long = "会".repeat(51);
    for query in [
        SearchMinutesQuery::new().page_size(15),
        base.query(" "),
        base.query(&long),
        base.page_size(0),
        base.page_size(31),
        base.user_id_type(" "),
        base.sorter(" "),
        base.page_token(""),
        base.owner_ids(&[]),
        base.owner_ids(&["private-owner"]),
        base.participant_ids(&["ou_"]),
        base.participant_ids(&["ou_private user"]),
        base.start_time("2026-12-23T12:00:00"),
        base.end_time("private-time"),
        base.start_time("2026-12-23T01:00:00Z")
            .end_time("2026-12-23T08:00:00+08:00"),
    ] {
        let err = sdk
            .minutes()
            .minutes
            .search(&query, &RequestOption::default())
            .await
            .unwrap_err();
        assert!(matches!(err, LarkError::IllegalParam(_)));
        assert!(!format!("{err:?} {err}").contains("private"));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

#[tokio::test]
async fn search_retries_the_failed_cursor_and_stops_on_missing_or_cyclic_tokens() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"has_more":true,"page_token":"","next_page_token":"not-supported"})),
        http_response(200, r#"{"code":2091005,"msg":"denied"}"#),
        success(json!({"has_more":true,"page_token":"other"})),
        success(json!({"has_more":true,"page_token":"start"})),
    ])
    .await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let option = user();
    let query = SearchMinutesQuery::new()
        .query("Weekly")
        .page_token("start");
    let mut missing = minutes.search_pages(query, &option);
    assert!(matches!(
        missing.next().await,
        Err(LarkError::MissingPageToken)
    ));
    assert!(missing.next().await.unwrap().is_none());
    let mut pages = minutes.search_pages(query, &option);
    assert!(matches!(pages.next().await,Err(LarkError::Api(err)) if err.code==2091005));
    assert_eq!(pages.next_page_token(), Some("start"));
    assert!(pages.next().await.unwrap().is_some());
    assert_eq!(pages.next_page_token(), Some("other"));
    assert!(matches!(
        pages.next().await,
        Err(LarkError::RepeatedPageToken)
    ));
    assert_eq!(pages.next_page_token(), None);
    assert!(pages.next().await.unwrap().is_none());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    for (request, cursor) in requests.iter().zip(["start", "start", "start", "other"]) {
        check(
            request,
            &format!("POST /open-apis/minutes/v1/minutes/search?page_token={cursor}"),
            "user",
            Some(json!({"query":"Weekly","sorter":"create_time_desc"})),
        );
    }
    server.abort();
}

#[tokio::test]
async fn search_redacts_typed_raw_and_compatibility_diagnostics() {
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let rejection = http_response_with_headers(
        403,
        "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
        r#"{"code":2091005,"msg":"private-echo","data":"private-data"}"#,
    );
    let (addr, server, requests) = mock_server_with_requests(vec![
        rejection.clone(),
        rejection.clone(),
        rejection,
        success(json!({"items":"private-malformed"})),
        success(json!({"items":[{"token":"private-token","display_info":"private-text"}]})),
    ])
    .await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let option = user();
    let minutes = sdk.minutes().minutes;
    let query = SearchMinutesQuery::new()
        .query("private-query")
        .owner_ids(&["ou_private-id"])
        .page_token("private-cursor");
    let typed = minutes.search(&query, &option).await.unwrap_err();
    let mut req = ApiReq::new(
        http::Method::POST,
        "/gateway/open-apis/minutes/v1/./minutes/extra/%2e%2e/search/?page_token=private-cursor",
    );
    req.body = Some(ReqBody::json(&query).unwrap());
    let bridge = sdk
        .go_compatibility()
        .request(
            GoCompatibilityEndpoint::PostMinutesV1MinutesSearch,
            [] as [(&str, &str); 0],
            [("page_token", "private-cursor")],
            req.body.clone(),
            &option,
        )
        .await
        .unwrap_err();
    let raw = sdk
        .raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &option)
        .await
        .unwrap_err();
    for err in [typed, bridge, raw] {
        assert!(!format!("{err:?} {err}").contains("private-"));
        let LarkError::Api(api) = err else {
            panic!("expected platform error")
        };
        assert_eq!(api.code, 2091005);
        assert_eq!(api.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let malformed = minutes.search(&query, &option).await.unwrap_err();
    assert!(!format!("{malformed:?} {malformed}").contains("private-"));
    let data = minutes.search(&query, &option).await.unwrap().data.unwrap();
    assert_eq!(
        data.items.unwrap()[0].token.as_deref(),
        Some("private-token")
    );
    drop(guard);
    assert_eq!(requests.lock().unwrap().len(), 5);
    let captured = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&captured);
    assert!(logs.contains("/open-apis/minutes/v1/minutes/search"));
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn subscriptions_pair_each_user_event_with_its_own_resource() {
    let responses = (0..8)
        .flat_map(|_| {
            [
                http_response(200, r#"{"code":0,"msg":"success"}"#),
                success(json!({})),
            ]
        })
        .collect();
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let vc = sdk.vc();
    let option = user();
    assert!(
        minutes
            .subscribe_generated(&option)
            .await
            .unwrap()
            .success()
    );
    minutes.unsubscribe_generated(&option).await.unwrap();
    vc.note().subscribe_generated(&option).await.unwrap();
    vc.note().unsubscribe_generated(&option).await.unwrap();
    for event in [
        ParticipantMeetingEvent::Started,
        ParticipantMeetingEvent::Joined,
        ParticipantMeetingEvent::Ended,
    ] {
        vc.meeting.subscribe(event, &option).await.unwrap();
        vc.meeting.unsubscribe(event, &option).await.unwrap();
    }
    for event in [
        RecordingEvent::Started,
        RecordingEvent::TranscriptGenerated,
        RecordingEvent::Ended,
    ] {
        vc.recording().subscribe(event, &option).await.unwrap();
        vc.recording().unsubscribe(event, &option).await.unwrap();
    }
    let expected = [
        ("minutes/v1/minutes", "minutes.minute.generated_v1"),
        ("vc/v1/notes", "vc.note.generated_v1"),
        (
            "vc/v1/meetings",
            "vc.meeting.participant_meeting_started_v1",
        ),
        ("vc/v1/meetings", "vc.meeting.participant_meeting_joined_v1"),
        ("vc/v1/meetings", "vc.meeting.participant_meeting_ended_v1"),
        ("vc/v1/recordings", "vc.recording.recording_started_v1"),
        (
            "vc/v1/recordings",
            "vc.recording.recording_transcript_generated_v1",
        ),
        ("vc/v1/recordings", "vc.recording.recording_ended_v1"),
    ];
    let requests = requests.lock().unwrap();
    let (pairs, remainder) = requests.as_chunks::<2>();
    assert_eq!(pairs.len(), expected.len());
    assert!(remainder.is_empty());
    for ((path, key), pair) in expected.into_iter().zip(pairs) {
        for (request, action) in pair.iter().zip(["subscription", "unsubscription"]) {
            check(
                request,
                &format!("POST /open-apis/{path}/{action}"),
                "user",
                Some(json!({"event_type": key})),
            );
            assert!(request.contains("content-type: application/json"));
        }
    }
    server.abort();
}

#[tokio::test]
async fn subscription_failures_never_replay_or_trigger_a_compensating_write() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(504, ""),
        http_response_with_headers(307, "Location: /unexpected-replay\r\n", ""),
        http_response(200, r#"{"code":99991663,"msg":"expired"}"#),
        http_response(200, r#"{"code":12345,"msg":"denied","data":false}"#),
    ])
    .await;
    let sdk = client(addr);
    let option = user();
    assert!(matches!(
        sdk.minutes().minutes.subscribe_generated(&option).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    assert!(matches!(
        sdk.vc().note().unsubscribe_generated(&option).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 307, .. }
        ))
    ));
    assert!(
        matches!(sdk.vc().meeting.subscribe(ParticipantMeetingEvent::Ended, &option).await, Err(LarkError::Api(err)) if err.code == 99991663)
    );
    assert!(
        matches!(sdk.vc().recording().unsubscribe(RecordingEvent::Ended, &option).await, Err(LarkError::Api(err)) if err.code == 12345)
    );
    assert_eq!(requests.lock().unwrap().len(), 4);
    server.abort();
}

#[tokio::test]
async fn minutes_read_decodes_the_platform_minute_and_keeps_legacy_field_names() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({
        "minute":{"token":"abc123","owner_id":"owner","title":"Review","url":"link",
                  "create_time":"1700000000000","duration":"0","cover":"image","note_id":"n1"}
    }))])
    .await;
    let detail = client(addr)
        .minutes()
        .minutes
        .get("abc123", Some("open_id"), &user())
        .await
        .unwrap();
    assert!(detail.success());
    let info = detail.data.unwrap().minutes.unwrap();
    assert_eq!(info.minutes_token.as_deref(), Some("abc123"));
    assert_eq!(info.topic.as_deref(), Some("Review"));
    assert_eq!(
        json!(info),
        json!({
            "minutes_token":"abc123","owner_id":"owner","topic":"Review","url":"link",
            "create_time":"1700000000000","duration":"0","cover":"image","note_id":"n1"
        })
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "GET /open-apis/minutes/v1/minutes/abc123?user_id_type=open_id",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn minutes_read_keeps_the_signed_media_url_without_following_it() {
    let link = "https://example.invalid/file?signature=private-signature%2B&part=2";
    let (addr, server, requests) =
        mock_server_with_requests(vec![success(json!({"download_url":link}))]).await;
    let response = client(addr)
        .minutes()
        .minute_media
        .get("abc123", &user())
        .await
        .unwrap();
    assert!(response.success());
    assert!(!format!("{response:?}").contains("raw_body"));
    let data = response.data.unwrap();
    assert_eq!(data.download_url.as_deref(), Some(link));
    assert_eq!(json!(data)["download_url"], link);
    assert!(!format!("{data:?}").contains("private-signature"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "GET /open-apis/minutes/v1/minutes/abc123/media",
        "user",
        None,
    );
    server.abort();
}

#[test]
fn minutes_reads_distinguish_missing_empty_and_legacy_data() {
    let empty: MinutesInfoData = serde_json::from_value(json!({"minute": {}})).unwrap();
    let info = empty.minutes.unwrap();
    assert!(info.minutes_token.is_none() && info.note_id.is_none() && info.duration.is_none());
    let missing: MinutesInfoData = serde_json::from_value(json!({})).unwrap();
    assert!(missing.minutes.is_none());
    let legacy = json!({"minutes":{"minutes_token":"legacy","topic":"title","owner_type":0}});
    let detail: MinutesInfoData = serde_json::from_value(legacy.clone()).unwrap();
    assert_eq!(json!(detail), legacy);
    let media: MinuteMediaData = serde_json::from_value(json!({"media":{"key":"value"}})).unwrap();
    assert!(media.download_url.is_none());
    assert_eq!(json!(media)["media"]["key"], "value");
    let empty: MinuteMediaData = serde_json::from_value(json!({"download_url":""})).unwrap();
    assert_eq!(empty.download_url.as_deref(), Some(""));
}

#[tokio::test]
async fn recording_links_lead_to_minutes_and_notes_only_on_explicit_reads() {
    let url = "https://meetings.feishu.cn/minutes/abc123/?from=share#section";
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(
            json!({"recording":{"id":"record1","meeting_id":"m1","url":url,"duration":"1000"}}),
        ),
        success(json!({"minute":{"token":"abc123","note_id":"note1"}})),
        success(json!({"note":{"note_display_type":2}})),
        success(json!({"recording":{"id":"record2"}})),
    ])
    .await;
    let sdk = client(addr);
    let option = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let recording = sdk
        .vc()
        .meeting_recording
        .get("会/%", Some("union_id"), &option)
        .await
        .unwrap()
        .data
        .unwrap()
        .recording
        .unwrap();
    let token = recording.minute_token().unwrap();
    assert_eq!(token, "abc123");
    assert_eq!(recording.url.as_deref(), Some(url));
    assert!(!format!("{recording:?}").contains("abc123"));
    assert_eq!(requests.lock().unwrap().len(), 1);
    let detail = sdk
        .minutes()
        .minutes
        .get(&token, None, &option)
        .await
        .unwrap()
        .data
        .unwrap()
        .minutes
        .unwrap();
    assert_eq!(requests.lock().unwrap().len(), 2);
    let note = sdk
        .vc()
        .note()
        .get(detail.note_id.as_deref().unwrap(), None, &option)
        .await
        .unwrap();
    assert!(note.data.unwrap().note.unwrap().is_unified());
    let other = sdk
        .vc()
        .meeting_recording
        .get("m2", None, &user())
        .await
        .unwrap();
    assert!(
        other
            .data
            .unwrap()
            .recording
            .unwrap()
            .minute_token()
            .is_none()
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    check(
        &requests[0],
        "GET /open-apis/vc/v1/meetings/%E4%BC%9A%2F%25/recording?user_id_type=union_id",
        "tenant",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/minutes/v1/minutes/abc123",
        "tenant",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/vc/v1/notes/note1",
        "tenant",
        None,
    );
    check(
        &requests[3],
        "GET /open-apis/vc/v1/meetings/m2/recording",
        "user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn statistics_preserve_raw_fields_visitor_order_and_millisecond_strings() {
    let raw = json!({"user_view_count":"2","page_view_count":"100","extra":true,
        "user_view_list":[{"user_id":"private-viewer","view_time":"1700000000123"},{"user_id":"viewer2"}]});
    let (addr, server, requests) = mock_server_with_requests(vec![
        success(json!({"statistics":raw})),
        success(json!({"download_url":""})),
        success(json!({"statistics":{"user_view_count":"0","user_view_list":[]}})),
    ])
    .await;
    let sdk = client(addr);
    let option = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    let minutes = sdk.minutes();
    let response = minutes
        .minute_statistics
        .get("文", Some("union_id"), &option)
        .await
        .unwrap();
    let data = response.data.unwrap();
    let stats = data.typed_statistics().unwrap().unwrap();
    assert!(!format!("{stats:?} {data:?}").contains("private-viewer"));
    assert_eq!(stats.user_view_count.as_deref(), Some("2"));
    assert_eq!(stats.page_view_count.as_deref(), Some("100"));
    let views = stats.user_view_list.unwrap();
    assert_eq!(views[0].user_id.as_deref(), Some("private-viewer"));
    assert_eq!(views[0].view_time.as_deref(), Some("1700000000123"));
    assert_eq!(views[1].user_id.as_deref(), Some("viewer2"));
    assert!(views[1].view_time.is_none());
    assert_eq!(data.statistics.unwrap().as_value(), &raw);
    let media = minutes.minute_media.get("文", &option).await.unwrap();
    assert_eq!(media.data.unwrap().download_url.as_deref(), Some(""));
    let data = minutes
        .minute_statistics
        .get("abc", None, &user())
        .await
        .unwrap()
        .data
        .unwrap();
    let zero = data.typed_statistics().unwrap().unwrap();
    assert_eq!(zero.user_view_count.as_deref(), Some("0"));
    assert!(zero.page_view_count.is_none());
    assert!(zero.user_view_list.unwrap().is_empty());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    check(
        &requests[0],
        "GET /open-apis/minutes/v1/minutes/%E6%96%87/statistics?user_id_type=union_id",
        "tenant",
        None,
    );
    check(
        &requests[1],
        "GET /open-apis/minutes/v1/minutes/%E6%96%87/media",
        "tenant",
        None,
    );
    check(
        &requests[2],
        "GET /open-apis/minutes/v1/minutes/abc/statistics",
        "user",
        None,
    );
    server.abort();
}

#[test]
fn typed_statistics_distinguish_absence_from_malformed_data() {
    for raw in [json!({}), json!({"statistics":null})] {
        let data: MinuteStatisticsData = serde_json::from_value(raw).unwrap();
        assert!(data.typed_statistics().unwrap().is_none());
    }
    let data: MinuteStatisticsData = serde_json::from_value(json!({"statistics":{}})).unwrap();
    assert!(
        data.typed_statistics()
            .unwrap()
            .unwrap()
            .user_view_list
            .is_none()
    );
    for raw in [
        json!([]),
        json!("private-data"),
        json!({"user_view_count":0}),
        json!({"user_view_list":[[]]}),
        json!({"user_view_list":[{"user_id":{"id":"private-viewer"}}]}),
    ] {
        let data: MinuteStatisticsData = serde_json::from_value(json!({"statistics":raw})).unwrap();
        let error = data.typed_statistics().unwrap_err();
        assert!(!format!("{error} {error:?}").contains("private-"));
        assert!(matches!(error, LarkError::InvalidMinuteStatistics));
        assert_eq!(data.statistics.unwrap().as_value(), &raw);
    }
}

#[tokio::test]
async fn minutes_and_recording_reads_reject_invalid_inputs_before_io() {
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let resource = sdk.vc().meeting_recording;
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer override".parse().unwrap(),
    );
    let override_client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .default_headers(headers.clone())
        .build()
        .unwrap();
    for id in ["", " ", ".", ".."] {
        assert!(matches!(
            resource.get(id, None, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for token in ["", " ", ".", "..", "foo/bar", "%2F", "abc?key", "a#b"] {
        assert_invalid_minutes_reads(&sdk, token, &user()).await;
    }
    let manual = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .build()
        .unwrap();
    for (sdk, option) in [
        (&manual, RequestOption::default()),
        (
            &sdk,
            RequestOption {
                headers: Some(headers),
                ..user()
            },
        ),
        (
            &sdk,
            RequestOption {
                file_download: true,
                ..user()
            },
        ),
        (
            &sdk,
            RequestOption {
                user_access_token: Some(" ".into()),
                ..Default::default()
            },
        ),
        (&override_client, user()),
    ] {
        assert_invalid_minutes_reads(sdk, "abc", &option).await;
        assert!(matches!(
            sdk.vc().meeting_recording.get("m", None, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    server.abort();
}

async fn assert_invalid_minutes_reads(sdk: &LarkClient, token: &str, option: &RequestOption) {
    let api = sdk.minutes();
    for error in [
        api.minutes.get(token, None, option).await.unwrap_err(),
        api.minute_media.get(token, option).await.unwrap_err(),
        api.minute_statistics
            .get(token, None, option)
            .await
            .unwrap_err(),
    ] {
        assert!(matches!(error, LarkError::IllegalParam(_)));
    }
}

#[tokio::test]
async fn recording_and_minutes_reads_protect_typed_and_raw_diagnostics() {
    static LOGS: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());
    let guard = capture_logs(&LOGS);
    let rejection = |status| {
        http_response_with_headers(
            status,
            "Content-Type: application/json\r\nX-Tt-Logid: safe-id\r\n",
            r#"{"code":2091005,"msg":"private-echo","data":"private-data"}"#,
        )
    };
    let mut responses = vec![rejection(200); 4];
    responses.extend(vec![rejection(403); 4]);
    responses.push(success(json!({"download_url":["private-malformed"]})));
    responses.push(success(
        json!({"download_url":"https://example.invalid/media?sig=private-signature"}),
    ));
    let (addr, server, requests) = mock_server_with_requests(responses).await;
    let sdk = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .log_req_at_debug()
        .build()
        .unwrap();
    let api = sdk.minutes();
    let option = user();
    let mut errors = vec![
        api.minutes
            .get("private-token", None, &option)
            .await
            .unwrap_err(),
        api.minute_media
            .get("private-token", &option)
            .await
            .unwrap_err(),
        api.minute_statistics
            .get("private-token", None, &option)
            .await
            .unwrap_err(),
        sdk.vc()
            .meeting_recording
            .get("private-meeting", None, &option)
            .await
            .unwrap_err(),
    ];
    for route in [
        "minutes/v1/minutes/private-token",
        "minutes/v1/minutes/private-token/media",
        "minutes/v1/minutes/private-token/statistics",
        "vc/v1/meetings/private-meeting/recording",
    ] {
        let req = ApiReq::new(
            http::Method::GET,
            format!("/gateway/open-apis/./extra/%2e%2e/{route}/?query=private-query"),
        );
        errors.push(
            sdk.raw_request_typed_with_token::<Value>(req, AccessTokenType::User, &option)
                .await
                .unwrap_err(),
        );
    }
    for error in errors {
        assert!(!format!("{error:?} {error}").contains("private-"));
        let LarkError::Api(api) = error else {
            panic!("expected platform error")
        };
        assert_eq!(api.code, 2091005);
        assert_eq!(api.error.unwrap().log_id.as_deref(), Some("safe-id"));
    }
    let bad = api
        .minute_media
        .get("private-token", &option)
        .await
        .unwrap_err();
    assert!(matches!(bad, LarkError::Transport(_)));
    assert!(!format!("{bad:?} {bad}").contains("private-"));
    let response = api
        .minute_media
        .get("private-token", &option)
        .await
        .unwrap();
    assert!(!format!("{response:?}").contains("private-"));
    assert!(
        response
            .data
            .unwrap()
            .download_url
            .unwrap()
            .ends_with("private-signature")
    );
    assert_eq!(requests.lock().unwrap().len(), 10);
    drop(guard);
    let logs = LOGS.lock().unwrap();
    let logs = String::from_utf8_lossy(&logs);
    for path in [
        "/open-apis/minutes/v1/minutes/:minute_token/media",
        "/open-apis/minutes/v1/minutes/:minute_token/statistics",
        "/open-apis/vc/v1/meetings/:meeting_id/recording",
    ] {
        assert!(logs.contains(path), "{path}");
    }
    assert!(!logs.contains("private-"));
    server.abort();
}

#[tokio::test]
async fn clip_preserves_intervals_as_decimal_strings_and_returns_the_original_link() {
    let url = "https://sample.feishu.cn/minutes/obclip?from=private-link#start";
    let reply = success(json!({"minute_url":url}));
    let (addr, server, requests) = mock_server_with_requests(vec![reply.clone(), reply]).await;
    let sdk = client(addr);
    let ranges = [
        ClipRange::new(0, 1001).unwrap(),
        ClipRange::new(900, 3400).unwrap(),
    ];
    for title in [None, Some("private-title")] {
        let response = sdk
            .minutes()
            .minutes
            .clip("source", &ranges, title, &user())
            .await
            .unwrap();
        assert!(!format!("{response:?} {:?}", response.data).contains("private-"));
        let clip = response.data.unwrap();
        assert_eq!(clip.minute_url.as_deref(), Some(url));
        assert_eq!(clip.minute_token().as_deref(), Some("obclip"));
    }
    server.abort();
    let sent = requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    let mut body = json!({"time_ranges":[{"start_time":"0","end_time":"1001"},{"start_time":"900","end_time":"3400"}]});
    let path = "POST /open-apis/minutes/v1/minutes/source/clip";
    check(&sent[0], path, "user", Some(body.clone()));
    body["title"] = json!("private-title");
    check(&sent[1], path, "user", Some(body));
}

#[tokio::test]
async fn clip_requires_valid_ranges_source_and_user_before_io() {
    for (start, end) in [(1, 0), (0, 1000), (100, 100), (u64::MAX, 1)] {
        assert!(ClipRange::new(start, end).is_err());
    }
    let (addr, server, requests) = mock_server_with_requests(vec![success(json!({}))]).await;
    let sdk = client(addr);
    let minutes = sdk.minutes().minutes;
    let ranges = [ClipRange::new(1, 2000).unwrap()];
    assert!(minutes.clip("source", &[], None, &user()).await.is_err());
    for token in ["", ".", "..", "x/y", "x%2F"] {
        assert!(minutes.clip(token, &ranges, None, &user()).await.is_err());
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
            .minutes()
            .minutes
            .clip("source", &ranges, None, &user())
            .await
            .is_err()
    );
    for option in [
        RequestOption::default(),
        RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..Default::default()
        },
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
        RequestOption {
            headers: Some(headers),
            ..user()
        },
        RequestOption {
            file_download: true,
            ..user()
        },
    ] {
        assert!(matches!(
            minutes.clip("source", &ranges, None, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    server.abort();
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn clip_redacts_rejections_and_never_replays_typed_or_raw_submissions() {
    for (reply, code) in [
        (http_response(504, "{}"), None),
        (
            http_response_with_headers(307, "Location: /redirect\r\n", ""),
            None,
        ),
        (
            http_response_with_headers(
                403,
                "X-Request-Id: safe-id\r\nContent-Type: application/json\r\n",
                r#"{"code":123,"msg":"private-echo","data":"private-data"}"#,
            ),
            Some(123),
        ),
        (
            http_response_with_headers(
                200,
                "X-Request-Id: safe-id\r\nContent-Type: application/json\r\n",
                r#"{"code":99991663,"msg":"private-echo","data":"private-data"}"#,
            ),
            Some(99991663),
        ),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![reply]).await;
        let sdk = client(addr);
        let mut req = ApiReq::new(
            http::Method::POST,
            "/gateway/extra/../open-apis/minutes/v1/minutes/other/%2e%2e/private-source/clip",
        );
        req.supported_access_token_types = vec![AccessTokenType::User];
        req.body=Some(ReqBody::json(&json!({"title":"private-title","time_ranges":[{"start_time":"0","end_time":"2000"}]})).unwrap());
        for err in [
            sdk.minutes()
                .minutes
                .clip(
                    "private-source",
                    &[ClipRange::new(0, 2000).unwrap()],
                    Some("private-title"),
                    &user(),
                )
                .await
                .unwrap_err(),
            sdk.raw_request_typed::<Value>(&req, &user())
                .await
                .unwrap_err(),
        ] {
            assert!(!format!("{err} {err:?}").contains("private-"));
            if let Some(code) = code {
                assert!(err.to_string().contains("safe-id"));
                assert!(matches!(err, LarkError::Api(e) if e.code == code));
            }
        }
        let raw = sdk.raw_request(&req, &user()).await;
        if code == Some(99991663) {
            assert!(
                String::from_utf8(raw.unwrap().raw_body)
                    .unwrap()
                    .contains("private-echo")
            );
        }
        server.abort();
        assert_eq!(requests.lock().unwrap().len(), 3);
    }
}
