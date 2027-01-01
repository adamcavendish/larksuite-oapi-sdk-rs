use std::error::Error;
use std::net::SocketAddr;
use std::time::Duration;

use larksuite_oapi_sdk_rs::service::auth::v3::InternalAppAccessTokenReqBody;
use larksuite_oapi_sdk_rs::service::slides_ai::v1::SlideImage;
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, Base64Failure, CodeError, DPoPError, EventError, EventResp,
    FormDataBuilder, HttpMethod, IoError, JsonCategory, JsonError, JsonPhase, LarkClient,
    LarkError, OAuthRejection, ParameterError, ParameterKind, ReqBody, RequestOption,
    SubmissionState, TimeoutPhase, TokenError, TransportError, WebhookCredentialsError,
};
use serde_json::json;

use crate::common::{self, http_response, http_response_with_headers, mock_server_with_requests};

fn assert_value_error<T: Error + Clone + PartialEq + Eq + Send + Sync + 'static>() {}

fn assert_private(error: &LarkError) {
    let mut current = Some(error as &dyn Error);
    while let Some(cause) = current {
        let diagnostic = format!("{cause:?} {cause}");
        assert!(!diagnostic.contains("private-"), "{diagnostic}");
        current = cause.source();
    }
}

#[test]
fn errors_are_owned_comparable_values() {
    assert_value_error::<LarkError>();
    assert_value_error::<CodeError>();
    assert_value_error::<TransportError>();
    assert_value_error::<JsonError>();
    assert_value_error::<IoError>();
    assert_value_error::<ParameterError>();
    assert_value_error::<EventError>();
    assert_value_error::<TokenError>();
    assert_value_error::<DPoPError>();
    assert_value_error::<OAuthRejection>();
    assert_value_error::<WebhookCredentialsError>();

    let missing = LarkError::missing_parameter("message_id");
    let invalid = LarkError::invalid_parameter("message_id");
    assert_eq!(missing, missing.clone());
    assert_ne!(missing, invalid);
    assert!(matches!(&missing, LarkError::IllegalParam(error)
        if error.field == "message_id" && error.kind == ParameterKind::Missing));
    assert_eq!(missing.submission_state(), SubmissionState::NotSubmitted);
    assert_eq!(missing.api_code(), None);
    assert_eq!(missing.status(), None);
    assert_eq!(missing.log_id(), None);
    assert!(!missing.is_retryable());

    let event: LarkError = EventError::Signature.into();
    assert_ne!(event, EventError::MissingSignature.into());
    assert_eq!(event.event(), Some(&EventError::Signature));
    assert_eq!(
        event.to_string(),
        "event error: signature verification failed"
    );
    let token: LarkError = TokenError::CacheRead.into();
    assert_ne!(token, TokenError::CacheWrite.into());
    assert_eq!(token.token_error(), Some(&TokenError::CacheRead));

    let io: LarkError = std::io::Error::new(std::io::ErrorKind::NotFound, "private-path").into();
    assert_eq!(io, io.clone());
    assert_private(&io);
    let api: LarkError = CodeError::new(42, "denied").with_log_id("  ").into();
    assert_eq!(api.api_code(), Some(42));
    assert_eq!(api.status(), None);
    assert_eq!(api.log_id(), None);
    assert_eq!(api.to_string(), "api error: code: 42, msg: denied");
    assert_ne!(api, CodeError::new(42, "denied").with_log_id("id").into());
}

#[test]
fn local_file_and_base64_failures_do_not_retain_input() {
    let path = std::path::Path::new(file!()).join("private-path");
    let Err(error) = FormDataBuilder::new().file_by_path("file", path, Some("text/plain")) else {
        panic!("a file cannot have a child path");
    };
    assert!(matches!(error, LarkError::Io(_)));
    assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
    assert_private(&error);

    let mut slide = SlideImage::default();
    slide.data = "private-".to_owned();
    let error = slide.decode().unwrap_err();
    assert_eq!(error, LarkError::InvalidBase64(Base64Failure::InvalidByte));
    assert_private(&error);
}

#[test]
fn retryability_and_submission_are_independent() {
    let timeout = |phase| {
        LarkError::from(TransportError::Timeout {
            phase,
            io: None,
            status: None,
            log_id: None,
        })
    };
    let connect = timeout(TimeoutPhase::Connect);
    let read = timeout(TimeoutPhase::Read);
    assert_ne!(connect, read);
    assert_eq!(connect.submission_state(), SubmissionState::NotSubmitted);
    assert_eq!(read.submission_state(), SubmissionState::Unconfirmed);
    for error in [
        connect,
        read,
        timeout(TimeoutPhase::Write),
        timeout(TimeoutPhase::Total),
    ] {
        assert_eq!(error, error.clone());
        assert!(error.is_timeout() && error.is_retryable());
        assert!(!error.is_rate_limited());
    }
    let expired = timeout(TimeoutPhase::Workflow);
    assert!(expired.is_timeout());
    assert!(!expired.is_retryable());
}

fn client(addr: SocketAddr, attempts: u32) -> LarkClient {
    LarkClient::builder("app", "private-secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(attempts)
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap()
}

fn request(kind: AccessTokenType) -> ApiReq {
    let mut req = ApiReq::new(HttpMethod::POST, "/open-apis/test/resource");
    req.supported_access_token_types = vec![kind];
    req
}

#[tokio::test]
async fn envelope_precedence_keeps_business_errors_separate_from_http_status() {
    let rejection = r#"{"code":7654321,"msg":"fallback","error":{"message":"rendered","log_id":""},"data":"wrong type"}"#;
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(
            200,
            "X-Tt-Logid: log-1\r\nX-Request-Id: req-1\r\n",
            rejection,
        ),
        http_response_with_headers(403, "X-Request-Id: req-2\r\n", "private-denial"),
        http_response_with_headers(403, "X-Request-Id: req-3\r\n", rejection),
        http_response_with_headers(
            200,
            "X-Request-Id: req-4\r\n",
            r#"{"code":7654321,"msg":"fallback","error":{"message":"rendered","log_id":"body-4","details":"unexpected"},"data":false}"#,
        ),
        http_response(403, "private-denial"),
    ])
    .await;
    let sdk = client(addr, 1);
    let req = request(AccessTokenType::None);
    let opts = RequestOption::default();
    for (status, code, id) in [
        (200, Some(7654321), "log-1"),
        (403, None, "req-2"),
        (403, Some(7654321), "req-3"),
        (200, Some(7654321), "body-4"),
    ] {
        let error = sdk.raw_request_typed::<u32>(&req, &opts).await.unwrap_err();
        assert_eq!(error, error.clone());
        assert_eq!(error.status(), Some(status));
        assert_eq!(error.api_code(), code);
        assert_eq!(error.log_id(), Some(id));
        assert_eq!(error.submission_state(), SubmissionState::Rejected);
        assert!(!error.is_retryable());
        if code.is_some() {
            let api = error.code_error().unwrap();
            assert_eq!(api.effective_message(), "rendered");
            assert_eq!(api.msg, "fallback");
        } else {
            assert!(matches!(
                error.transport(),
                Some(TransportError::Status { status: 403, .. })
            ));
            assert!(error.code_error().is_none());
            assert_private(&error);
        }
    }
    let raw = sdk.raw_request(&req, &opts).await.unwrap();
    assert_eq!(raw.raw_body, b"private-denial");
    assert_eq!(raw.check_status().unwrap_err().status(), Some(403));
    assert_eq!(requests.lock().unwrap().len(), 5);
    server.abort();
}

#[tokio::test]
async fn json_resources_reject_download_mode_before_sending() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(400, "denied"),
        http_response(200, r#"{"code":9,"msg":"denied"}"#),
    ])
    .await;
    let sdk = client(addr, 1);
    let opts = RequestOption {
        file_download: true,
        ..common::tenant_option()
    };
    let departments = sdk.contact().department;
    let id = "department";
    let managed = RequestOption {
        file_download: true,
        ..Default::default()
    };
    for error in [
        departments.delete(id, None, &opts).await.unwrap_err(),
        departments.get(id, None, None, &opts).await.unwrap_err(),
        departments.get(id, None, None, &managed).await.unwrap_err(),
    ] {
        assert!(matches!(&error, LarkError::IllegalParam(param)
            if param.field == "file_download" && param.kind == ParameterKind::Unsupported));
        assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
    }
    assert!(requests.lock().unwrap().is_empty());

    // These methods still accept custom headers and report the server's rejection.
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::AUTHORIZATION,
        "Bearer tenant-token".parse().unwrap(),
    );
    let json = RequestOption {
        file_download: false,
        headers: Some(headers),
        ..opts
    };
    let delete = departments.delete(id, None, &json).await.unwrap_err();
    assert_eq!(delete.submission_state(), SubmissionState::Rejected);
    assert_eq!(delete.status(), Some(400));
    let get = departments.get(id, None, None, &json).await.unwrap_err();
    assert_eq!(get.submission_state(), SubmissionState::Rejected);
    assert_eq!(get.status(), Some(200));
    assert_eq!(get.api_code(), Some(9));
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn encoding_failure_and_malformed_receipt_are_distinct_and_redacted() {
    struct CannotEncode;
    impl serde::Serialize for CannotEncode {
        fn serialize<S: serde::Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("private-encoding"))
        }
    }
    let encode = EventResp::success(CannotEncode).unwrap_err();
    assert!(matches!(&encode, LarkError::Json(error) if error.phase == JsonPhase::Encode));
    assert_eq!(encode.submission_state(), SubmissionState::NotSubmitted);
    assert_private(&encode);
    let (addr, server, _) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "X-Request-Id: receipt\r\n",
        r#"{"code":0,"data":"private-decode"}"#,
    )])
    .await;
    let decode = client(addr, 1)
        .raw_request_typed::<u32>(&request(AccessTokenType::None), &RequestOption::default())
        .await
        .unwrap_err();
    assert_ne!(encode, decode);
    assert!(matches!(&decode, LarkError::Json(error)
        if error.phase == JsonPhase::Decode && error.category == JsonCategory::Data));
    assert_eq!(decode.status(), Some(200));
    assert_eq!(decode.log_id(), Some("receipt"));
    assert_eq!(decode.submission_state(), SubmissionState::Unconfirmed);
    assert_private(&decode);
    server.abort();
}

#[tokio::test]
async fn empty_responses_and_missing_required_data_are_distinct() {
    let (addr, server, _) = mock_server_with_requests(vec![
        http_response(204, ""),
        http_response(200, ""),
        http_response(200, r#"{"code":9,"data":false}"#),
        http_response(200, ""),
        http_response_with_headers(
            200,
            "X-Request-Id: missing\r\n",
            r#"{"code":0,"data":null}"#,
        ),
        http_response(200, r#"{"code":0,"data":{}}"#),
        http_response(200, r#"{"code":0,"data":false}"#),
    ])
    .await;
    let sdk = client(addr, 1);
    let opts = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    sdk.contact()
        .department
        .delete("department", None, &opts)
        .await
        .unwrap();
    let agent = sdk.task_v2().agent();
    agent.update_profile("", &opts).await.unwrap();
    let rejection = agent.update_profile("", &opts).await.unwrap_err();
    assert_eq!(rejection.api_code(), Some(9));
    let empty = agent.register(&opts).await.unwrap_err();
    let json = empty
        .json_error()
        .expect("required response must report a decoder failure");
    assert_eq!(json.category, JsonCategory::Eof);
    assert_eq!(json.phase, JsonPhase::Decode);
    assert_eq!(json.status, Some(200));
    assert_eq!(json.line, None);
    assert_eq!(json.column, None);
    let missing = agent
        .register(&opts)
        .await
        .unwrap()
        .into_data()
        .unwrap_err();
    assert!(matches!(
        missing,
        LarkError::MissingResponseField { field: "data", .. }
    ));
    assert_eq!(missing.status(), Some(200));
    assert_eq!(missing.log_id(), Some("missing"));
    assert_eq!(missing.submission_state(), SubmissionState::InvalidReceipt);
    assert!(
        agent
            .register(&opts)
            .await
            .unwrap()
            .into_data()
            .unwrap()
            .agent
            .is_none()
    );
    let (_, raw) = sdk
        .raw_request_typed::<bool>(&request(AccessTokenType::None), &RequestOption::default())
        .await
        .unwrap();
    assert_eq!(raw.data, Some(false));
    server.abort();
}

#[tokio::test]
async fn directory_and_okr_writes_accept_zero_byte_success() {
    let option = RequestOption {
        tenant_access_token: Some("tenant".into()),
        ..Default::default()
    };
    for status in [200, 204] {
        let (addr, server, requests) = mock_server_with_requests(vec![http_response_with_headers(
            status,
            "X-Request-Id: write-id\r\n",
            "",
        )])
        .await;
        let sdk = client(addr, 1);
        let directory = sdk.directory();
        let rules = directory.collaboration_rule;
        let departments = directory.department;
        let employees = directory.employee;
        let results = [
            rules.delete("rule", None, None, &option).await,
            rules
                .update("rule", &Default::default(), None, None, &option)
                .await,
            departments.delete("department", None, None, &option).await,
            departments
                .patch("department", &Default::default(), None, None, None, &option)
                .await,
            employees
                .delete("employee", None, None, None, None, &option)
                .await,
            employees
                .patch("employee", &Default::default(), None, None, None, &option)
                .await,
            employees
                .regular("employee", None, None, None, None, &option)
                .await,
            employees
                .resurrect("employee", None, None, None, None, &option)
                .await,
            employees
                .to_be_resigned("employee", &Default::default(), None, None, None, &option)
                .await,
            sdk.okr().progress_record.delete("progress", &option).await,
        ];
        assert_eq!(requests.lock().unwrap().len(), results.len());
        for result in results {
            let response = result.unwrap();
            assert!(response.success());
            assert!(response.code_error.is_none());
            assert_eq!(response.api_resp.status_code, status);
            assert_eq!(response.api_resp.request_id(), Some("write-id"));
            assert!(response.api_resp.raw_body.is_empty());
        }
        server.abort();
    }
}

#[tokio::test]
async fn directory_and_okr_reject_malformed_bodies_and_missing_required_envelopes() {
    let option = RequestOption {
        user_access_token: Some("private-user".into()),
        ..Default::default()
    };
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(200, "  "),
        http_response(200, "private-malformed"),
        http_response_with_headers(
            200,
            "X-Request-Id: rejected\r\n",
            r#"{"code":7,"data":false}"#,
        ),
        http_response(403, ""),
        http_response(204, ""),
    ])
    .await;
    let sdk = client(addr, 1);
    let rules = sdk.directory().collaboration_rule;
    let records = sdk.okr().progress_record;
    for error in [
        rules
            .delete("private-rule", None, None, &option)
            .await
            .unwrap_err(),
        records
            .delete("private-progress", &option)
            .await
            .unwrap_err(),
    ] {
        assert_eq!(error.json_error().unwrap().phase, JsonPhase::Decode);
        assert_eq!(error.status(), Some(200));
        assert_private(&error);
    }
    let rejection = records
        .delete("private-progress", &option)
        .await
        .unwrap_err();
    assert_eq!(rejection.api_code(), Some(7));
    assert_eq!(rejection.log_id(), Some("rejected"));
    assert_private(&rejection);
    let denied = rules
        .delete("private-rule", None, None, &option)
        .await
        .unwrap_err();
    assert!(matches!(
        denied.transport(),
        Some(TransportError::Status { status: 403, .. })
    ));
    assert_private(&denied);
    for error in [
        rules
            .list(None, None, None, None, &option)
            .await
            .unwrap_err(),
        records.get("progress", None, &option).await.unwrap_err(),
        sdk.raw_request_typed::<()>(&request(AccessTokenType::None), &RequestOption::default())
            .await
            .unwrap_err(),
    ] {
        assert_eq!(error.json_error().unwrap().category, JsonCategory::Eof);
        assert_eq!(error.status(), Some(204));
    }
    assert_eq!(requests.lock().unwrap().len(), 7);
    server.abort();
}

#[tokio::test]
async fn credential_failure_keeps_diagnostics_without_reporting_a_resource_rejection() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response_with_headers(
        403, "X-Request-Id: credential-id\r\n",
        r#"{"code":777,"msg":"private-server","error":{"message":"private-message"},"data":"private-data"}"#,
    )]).await;
    let error = client(addr, 2)
        .raw_request(&request(AccessTokenType::Tenant), &RequestOption::default())
        .await
        .unwrap_err();
    assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
    assert_eq!(error.api_code(), Some(777));
    assert_eq!(error.status(), Some(403));
    assert_eq!(error.log_id(), Some("credential-id"));
    assert_private(&error);
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].starts_with("POST /open-apis/auth/"));
    server.abort();
}

#[tokio::test]
async fn later_rejection_does_not_erase_previous_delivery_uncertainty() {
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(504, "X-Tt-Logid: first\r\n", ""),
        http_response_with_headers(200, "X-Request-Id: second\r\n", r#"{"code":782}"#),
    ])
    .await;
    let error = client(addr, 2)
        .raw_request_typed::<u32>(&request(AccessTokenType::None), &RequestOption::default())
        .await
        .unwrap_err();
    assert_eq!(error.api_code(), Some(782));
    assert_eq!(error.log_id(), Some("second"));
    assert_eq!(error.status(), Some(200));
    assert_eq!(error.submission_state(), SubmissionState::Unconfirmed);
    assert!(matches!(&error, LarkError::Unconfirmed {prior, ..}
        if prior.is_timeout() && prior.log_id() == Some("first") && prior.status() == Some(504)));
    assert_eq!(requests.lock().unwrap().len(), 2);
    server.abort();
}

#[tokio::test]
async fn retried_reads_return_the_final_rejection_but_keyed_sends_may_have_succeeded() {
    for (method, path, write) in [
        (HttpMethod::GET, "/open-apis/test/resource", false),
        (HttpMethod::POST, "/open-apis/task/v2/tasks/search", false),
        (HttpMethod::POST, "/open-apis/im/v1/messages/search", false),
        (HttpMethod::POST, "/open-apis/im/v1/messages", true),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![
            http_response_with_headers(504, "X-Tt-Logid: first\r\n", ""),
            http_response_with_headers(403, "X-Request-Id: second\r\n", r#"{"code":123}"#),
        ])
        .await;
        let mut req = ApiReq::new(method, path);
        if req.http_method == HttpMethod::POST {
            let body = if write {
                json!({"uuid":"once","msg_type":"text","content":"{}"})
            } else {
                json!({"query":"work"})
            };
            req.body = Some(ReqBody::Json(body.into()));
        }
        let options = RequestOption {
            user_access_token: Some("user".to_owned()),
            ..Default::default()
        };
        let error = client(addr, 2)
            .raw_request_typed_with_token::<u32>(req, AccessTokenType::User, &options)
            .await
            .unwrap_err();
        assert_eq!(error.api_code(), Some(123), "{path}");
        assert_eq!(error.status(), Some(403), "{path}");
        assert_eq!(error.log_id(), Some("second"), "{path}");
        if write {
            assert_eq!(error.submission_state(), SubmissionState::Unconfirmed);
            assert!(matches!(&error, LarkError::Unconfirmed { prior, source }
                if prior.status() == Some(504) && matches!(source.as_ref(), LarkError::Api(_))));
        } else {
            assert_eq!(error.submission_state(), SubmissionState::Rejected);
            assert!(matches!(error, LarkError::Api(_)), "{path}");
        }
        assert_eq!(requests.lock().unwrap().len(), 2, "{path}");
        server.abort();
    }
}

#[tokio::test]
async fn sending_in_progress_is_scoped_to_message_delivery() {
    for status in [200, 400] {
        for (path, expected) in [
            ("/open-apis/im/v1/messages", SubmissionState::Unconfirmed),
            (
                "/open-apis/im/v1/messages/id/reply",
                SubmissionState::Unconfirmed,
            ),
            (
                "/open-apis/im/v1/messages/id/forward",
                SubmissionState::Unconfirmed,
            ),
            (
                "/open-apis/im/v1/messages/merge_forward",
                SubmissionState::Unconfirmed,
            ),
            (
                "/open-apis/im/v1/threads/id/forward",
                SubmissionState::Unconfirmed,
            ),
            (
                "/open-apis/im/v1/messages/search",
                SubmissionState::Rejected,
            ),
        ] {
            let (addr, server, requests) =
                mock_server_with_requests(vec![http_response_with_headers(
                    status,
                    "X-Request-Id: pending\r\n",
                    r#"{"code":230049,"msg":"private-echo","data":"wrong type"}"#,
                )])
                .await;
            let options = RequestOption {
                tenant_access_token: Some("tenant".to_owned()),
                ..Default::default()
            };
            let error = client(addr, 2)
                .raw_request_typed_with_token::<u32>(
                    ApiReq::new(HttpMethod::POST, path),
                    AccessTokenType::Tenant,
                    &options,
                )
                .await
                .unwrap_err();
            assert_eq!(error.api_code(), Some(230049));
            assert_eq!(error.status(), Some(status));
            assert_eq!(error.log_id(), Some("pending"));
            assert_eq!(error.submission_state(), expected, "{path}");
            assert!(!error.is_retryable());
            assert_private(&error);
            assert_eq!(requests.lock().unwrap().len(), 1);
            server.abort();
        }
    }
}

#[tokio::test]
async fn optional_diagnostics_do_not_replace_a_stalled_gateway_status() {
    for status in [429, 504] {
        let (addr, server, requests, release) = common::mock_server_with_gated_body(
            status,
            "Content-Type: application/json\r\nX-Request-Id: gateway\r\n",
            r#"{"msg":"private-echo","#,
            vec![r#""code":123}"#],
        )
        .await;
        let sdk = LarkClient::builder("app", "private-secret")
            .base_url(format!("http://{addr}"))
            .max_attempts(1)
            .timeout(Duration::from_millis(300))
            .build()
            .unwrap();
        let error = tokio::time::timeout(
            Duration::from_secs(3),
            sdk.raw_request(&request(AccessTokenType::None), &RequestOption::default()),
        )
        .await
        .expect("diagnostic read must be bounded")
        .unwrap_err();
        assert_eq!(error.status(), Some(status));
        assert_eq!(error.api_code(), None);
        assert_eq!(error.log_id(), Some("gateway"));
        assert_eq!(error.is_timeout(), status == 504);
        assert_eq!(error.is_rate_limited(), status == 429);
        assert!(error.is_retryable());
        assert_private(&error);
        assert_eq!(requests.lock().unwrap().len(), 1);
        drop(release);
        server.abort();
    }
}

#[tokio::test]
async fn unusable_legacy_token_never_reaches_the_resource() {
    for (body, invalid) in [
        (r#"{"code":0,"tenant_access_token":null}"#, false),
        (r#"{"code":0}"#, false),
        (r#"{"code":0,"tenant_access_token":"  "}"#, true),
        (
            r#"{"code":"private-code","tenant_access_token":"private-token"}"#,
            true,
        ),
    ] {
        let (addr, server, requests) = mock_server_with_requests(vec![http_response_with_headers(
            200,
            "X-Request-Id: token-id\r\n",
            body,
        )])
        .await;
        let error = client(addr, 1)
            .raw_request(&request(AccessTokenType::Tenant), &RequestOption::default())
            .await
            .unwrap_err();
        assert_eq!(error.status(), Some(200));
        assert_eq!(error.log_id(), Some("token-id"));
        assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
        match error.cause() {
            LarkError::MissingResponseField {
                field: "tenant_access_token",
                ..
            } => assert!(!invalid),
            LarkError::InvalidResponseField {
                field: "tenant_access_token",
                ..
            }
            | LarkError::Json(_) => assert!(invalid),
            other => panic!("unexpected error {other:?}"),
        }
        assert_private(&error);
        assert_eq!(requests.lock().unwrap().len(), 1);
        server.abort();
    }
}

#[tokio::test]
async fn generated_and_raw_token_routes_never_return_credential_echoes_in_errors() {
    let response = || {
        http_response_with_headers(
            400,
            "Content-Type: application/json\r\nX-Request-Id: credential-id\r\n",
            r#"{"code":19002,"msg":"private-secret","error":{"message":"private-token"},"data":"private-body"}"#,
        )
    };
    let (addr, server, _) = mock_server_with_requests(vec![response(), response()]).await;
    let sdk = client(addr, 1);
    let opts = RequestOption::default();
    let mut req = ApiReq::new(
        HttpMethod::POST,
        "/open-apis/authen/v1/oidc/refresh_access_token",
    );
    req.supported_access_token_types = vec![AccessTokenType::None];
    for error in [
        sdk.auth()
            .app_access_token
            .internal(&InternalAppAccessTokenReqBody::default(), &opts)
            .await
            .unwrap_err(),
        sdk.raw_request_typed::<u32>(&req, &opts).await.unwrap_err(),
    ] {
        assert_eq!(error.api_code(), Some(19002));
        assert_eq!(error.status(), Some(400));
        assert_eq!(error.log_id(), Some("credential-id"));
        assert_private(&error);
    }
    server.abort();
}
