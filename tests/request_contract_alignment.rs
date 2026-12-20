mod common;

use common::{
    check, http_response, http_response_with_headers, mock_server_with_binary_responses,
    mock_server_with_requests,
};
use larksuite_oapi_sdk_rs::service::acs::GetUserFaceQuery;
use larksuite_oapi_sdk_rs::service::common::DownloadResp;
use larksuite_oapi_sdk_rs::{
    AccessTokenType, ApiReq, FormDataBuilder, LarkClient, LarkError, RequestOption,
};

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
    use tracing_subscriber::fmt::MakeWriter;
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
    assert!(matches!(partial, LarkError::Http(_)));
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
