mod common;

use std::net::SocketAddr;

use larksuite_oapi_sdk_rs::service::spark::v1::{
    DownloadAppStorageQuery, GetFileAppStorageQuery, ListFilesAppStorageQuery,
};
use larksuite_oapi_sdk_rs::{
    GoCompatibilityEndpoint, LarkClient, LarkError, ParameterKind, RequestOption, SubmissionState,
};

use common::{check, http_response, http_response_with_headers, mock_server_with_requests};

fn client(addr: SocketAddr) -> LarkClient {
    LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .disable_token_cache()
        .max_attempts(1)
        .build()
        .unwrap()
}

fn user() -> RequestOption {
    RequestOption {
        user_access_token: Some("storage-user".into()),
        ..Default::default()
    }
}

#[tokio::test]
async fn storage_management_uses_user_auth_and_exact_protocol_contracts() {
    let success = http_response(200, r#"{"code":0,"data":{}}"#);
    let partial_batch_result = serde_json::json!({
        "results": [
            {"status":"ok","file":{"path":"/folder/report.pdf"}},
            {"status":"failed","error_code":"400000008"}
        ]
    });
    let mut responses = vec![success; 7];
    responses.push(http_response(
        200,
        &format!(r#"{{"code":0,"data":{partial_batch_result}}}"#),
    ));
    let (addr, handle, requests) = mock_server_with_requests(responses).await;
    let client = client(addr);
    let storage = client.spark().app_storage;
    let option = user();

    storage
        .list_files(
            &ListFilesAppStorageQuery::new("cli_a/b")
                .page_size(20)
                .page_token("next token")
                .name("report.pdf")
                .path("/folder/report.pdf")
                .content_type("application/pdf")
                .size_gt(10)
                .size_lt(100)
                .uploaded_since("2026-09-01T00:00:00Z")
                .uploaded_until("2026-09-02T00:00:00Z"),
            &option,
        )
        .await
        .unwrap();
    storage
        .get_file(
            &GetFileAppStorageQuery::new("cli_a/b", "/folder/report.pdf"),
            &option,
        )
        .await
        .unwrap();
    storage
        .sign_file(
            "cli_a/b",
            &serde_json::json!({"path":"/folder/report.pdf","expires_in":60}),
            &option,
        )
        .await
        .unwrap();
    storage
        .sign_file(
            "cli_a/b",
            &serde_json::json!({"path":"/folder/report.pdf"}),
            &option,
        )
        .await
        .unwrap();
    storage.get_file_quota("cli_a/b", &option).await.unwrap();
    storage
        .pre_upload_file(
            "cli_a/b",
            &serde_json::json!({"file_name":"report.pdf","file_size":42,"content_type":"application/pdf"}),
            &option,
        )
        .await
        .unwrap();
    storage
        .upload_file_callback(
            "cli_a/b",
            &serde_json::json!({"upload_id":"upload-1","etag":"\"etag-1\""}),
            &option,
        )
        .await
        .unwrap();
    let batch_remove = storage
        .batch_remove_files(
            "cli_a/b",
            &serde_json::json!({"paths":["/folder/report.pdf","/missing.pdf"]}),
            &option,
        )
        .await
        .unwrap();
    assert_eq!(batch_remove.data.unwrap().as_value(), &partial_batch_result);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 8);
    let request_lines = requests
        .iter()
        .map(|request| request.lines().next().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        request_lines,
        [
            "GET /open-apis/spark/v1/apps/cli_a%2Fb/storage/file_list?name=report.pdf&page_size=20&page_token=next+token&path=%2Ffolder%2Freport.pdf&size_gt=10&size_lt=100&type=application%2Fpdf&uploaded_since=2026-09-01T00%3A00%3A00Z&uploaded_until=2026-09-02T00%3A00%3A00Z HTTP/1.1",
            "GET /open-apis/spark/v1/apps/cli_a%2Fb/storage/file?path=%2Ffolder%2Freport.pdf HTTP/1.1",
            "POST /open-apis/spark/v1/apps/cli_a%2Fb/storage/file_sign HTTP/1.1",
            "POST /open-apis/spark/v1/apps/cli_a%2Fb/storage/file_sign HTTP/1.1",
            "GET /open-apis/spark/v1/apps/cli_a%2Fb/storage/file_quota HTTP/1.1",
            "POST /open-apis/spark/v1/apps/cli_a%2Fb/storage/file_pre_upload HTTP/1.1",
            "POST /open-apis/spark/v1/apps/cli_a%2Fb/storage/file_upload_callback HTTP/1.1",
            "POST /open-apis/spark/v1/apps/cli_a%2Fb/storage/file_batch_remove HTTP/1.1",
        ]
    );
    for request in requests.iter() {
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer storage-user")
        );
    }
    for (request, expected_body) in requests.iter().skip(2).zip([
        Some(serde_json::json!({"path":"/folder/report.pdf","expires_in":60})),
        Some(serde_json::json!({"path":"/folder/report.pdf"})),
        None,
        Some(serde_json::json!({"file_name":"report.pdf","file_size":42,"content_type":"application/pdf"})),
        Some(serde_json::json!({"upload_id":"upload-1","etag":"\"etag-1\""})),
        Some(serde_json::json!({"paths":["/folder/report.pdf","/missing.pdf"]})),
    ]) {
        let body = request.split_once("\r\n\r\n").map(|(_, body)| body).unwrap_or("");
        match expected_body {
            Some(expected_body) => assert_eq!(serde_json::from_str::<serde_json::Value>(body).unwrap(), expected_body),
            None => assert!(body.is_empty()),
        }
    }
    handle.abort();
}

#[tokio::test]
async fn storage_management_preserves_api_errors_and_requires_user_auth() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(
        200,
        r#"{"code":99991672,"msg":"permission denied"}"#,
    )])
    .await;

    let error = client(addr)
        .spark()
        .app_storage
        .get_file_quota(
            "cli_a",
            &RequestOption {
                user_access_token: Some("storage-user".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        LarkError::Api(ref error) if error.code == 99991672
    ));

    let missing_user_token = client(addr)
        .spark()
        .app_storage
        .get_file_quota("cli_a", &RequestOption::default())
        .await
        .unwrap_err();
    assert!(!missing_user_token.to_string().is_empty());
    assert_eq!(requests.lock().unwrap().len(), 1);
    handle.abort();
}

#[tokio::test]
async fn storage_download_accepts_file_mode_and_the_json_bridge_rejects_it() {
    let (addr, server, requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Type: application/octet-stream\r\n",
        "file\0bytes",
    )])
    .await;
    let sdk = client(addr);
    let option = RequestOption {
        file_download: true,
        ..user()
    };
    let error = sdk
        .go_compatibility()
        .request(
            GoCompatibilityEndpoint::GetSparkV1AppsByAppIdStorage,
            [("app_id", "app/1")],
            [("file_key", "key")],
            None,
            &option,
        )
        .await
        .unwrap_err();
    assert!(matches!(&error, LarkError::IllegalParam(param)
        if param.field == "file_download" && param.kind == ParameterKind::Unsupported));
    assert_eq!(error.submission_state(), SubmissionState::NotSubmitted);
    assert!(requests.lock().unwrap().is_empty());

    let query = DownloadAppStorageQuery::new("app/1").file_key("key");
    let file = sdk
        .spark()
        .app_storage
        .download_by_query(&query, &option)
        .await
        .unwrap();
    assert_eq!(file.data, b"file\0bytes");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    check(
        &requests[0],
        "GET /open-apis/spark/v1/apps/app%2F1/storage?file_key=key",
        "storage-user",
        None,
    );
    server.abort();
}

#[tokio::test]
async fn storage_download_requires_user_and_selector_and_rejects_error_bodies() {
    let rejected = r#"{"code":123456,"msg":"private-echo"}"#;
    let (addr, server, requests) = mock_server_with_requests(vec![
        http_response(403, rejected),
        http_response(200, rejected),
        http_response(206, "partial"),
        http_response_with_headers(200, "Content-Type: application/octet-stream\r\n", rejected),
    ])
    .await;
    let client = client(addr);
    let storage = client.spark().app_storage;
    let query = DownloadAppStorageQuery::new("app/1").file_key("key");
    for option in [
        RequestOption::default(),
        RequestOption {
            user_access_token: Some(" ".into()),
            ..Default::default()
        },
    ] {
        assert!(matches!(
            storage.download_by_query(&query, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    for invalid in [
        DownloadAppStorageQuery::new("app"),
        DownloadAppStorageQuery::new("app")
            .file_key(" ")
            .file_url(""),
    ] {
        assert!(matches!(
            storage.download_by_query(&invalid, &user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!(requests.lock().unwrap().is_empty());
    for _ in 0..2 {
        let err = storage
            .download_by_query(&query, &user())
            .await
            .unwrap_err();
        assert!(matches!(&err, LarkError::Api(e) if e.code == 123456));
        assert!(!format!("{err:?} {err}").contains("private-"));
    }
    assert!(storage.download_by_query(&query, &user()).await.is_err());
    let by_url = DownloadAppStorageQuery::new("app/1")
        .file_key(" ")
        .file_url("/file");
    let file = storage.download_by_query(&by_url, &user()).await.unwrap();
    assert_eq!(file.data, rejected.as_bytes());
    server.abort();
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[0].starts_with("GET /open-apis/spark/v1/apps/app%2F1/storage?file_key=key "));
    assert!(
        requests[3].starts_with("GET /open-apis/spark/v1/apps/app%2F1/storage?file_url=%2Ffile ")
    );
}
