use super::prelude::*;
use std::time::Duration;

use larksuite_oapi_sdk_rs::LarkClient;
use larksuite_oapi_sdk_rs::service::common::{DownloadBody, DownloadStreamResp};

// ── IM ──

fn message_resource_download_query() -> GetMessageResourceDownloadQuery<'static> {
    GetMessageResourceDownloadQuery::new("msg-1", "file-key-1", "image")
}

async fn open_message_resource_stream(client: &LarkClient) -> DownloadStreamResp {
    let query = message_resource_download_query();
    tokio::time::timeout(
        Duration::from_secs(1),
        client
            .im()
            .message_resource
            .get_stream_by_query(&query, &RequestOption::default()),
    )
    .await
    .unwrap()
    .unwrap()
}

async fn next_body_chunk(body: &mut DownloadBody) -> bytes::Bytes {
    tokio::time::timeout(Duration::from_secs(1), body.next_chunk())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
}

async fn collect_body(body: &mut DownloadBody) -> Vec<u8> {
    let mut data = Vec::new();
    while let Some(chunk) = body.next_chunk().await.unwrap() {
        data.extend_from_slice(&chunk);
    }
    data
}

#[tokio::test]
async fn im_message_resource_download_smoke() {
    let body = "resource-bytes";
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Disposition: attachment; filename=\"resource.bin\"\r\nContent-Type: application/octet-stream\r\n",
        body,
    )])
    .await;

    let client = client_for(addr);
    let resp = client
        .im()
        .message_resource
        .get("msg-1", "file-key-1", "image", &RequestOption::default())
        .await
        .unwrap();

    assert_eq!(resp.file_name.as_deref(), Some("resource.bin"));
    resp.api_resp.check_status().unwrap();
    assert_eq!(resp.data, body.as_bytes());
    assert_eq!(resp.api_resp.raw_body, body.as_bytes());
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/im/v1/messages/msg-1/resources/file-key-1?"));
    assert!(request.contains("type=image"));
}

#[tokio::test]
async fn im_download_status_errors_leave_buffered_and_streamed_bodies_readable() {
    for (status, content_type, body) in [
        (404, "application/json", r#"{"code":123,"msg":"not found"}"#),
        (502, "text/plain", "bad gateway"),
    ] {
        let reply =
            http_response_with_headers(status, &format!("Content-Type: {content_type}\r\n"), body);
        let (addr, _server, _) = mock_server_with_requests(vec![reply.clone(), reply]).await;
        let client = client_for(addr);
        let buffered = client
            .im()
            .file
            .get("key", &RequestOption::default())
            .await
            .unwrap();
        assert_eq!(buffered.api_resp.status_code, status);
        assert!(buffered.api_resp.check_status().is_err());
        assert_eq!(buffered.data, body.as_bytes());

        let mut streamed = open_message_resource_stream(&client).await;
        assert_eq!(streamed.api_resp.status_code, status);
        assert!(streamed.api_resp.check_status().is_err());
        assert_eq!(collect_body(&mut streamed.body).await, body.as_bytes());
    }
}

#[tokio::test]
async fn im_message_resource_stream_download_smoke() {
    let body = "resource-bytes";
    let (addr, _handle, _requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Disposition: attachment; filename=\"resource-stream.bin\"\r\nContent-Type: application/octet-stream\r\n",
        body,
    )])
    .await;

    let client = client_for(addr);
    let mut resp = open_message_resource_stream(&client).await;

    assert_eq!(resp.file_name.as_deref(), Some("resource-stream.bin"));
    assert_eq!(resp.content_length, Some(body.len() as u64));
    assert_eq!(resp.api_resp.status_code, 200);
    assert!(resp.api_resp.raw_body.is_empty());

    let data = collect_body(&mut resp.body).await;

    assert_eq!(data, body.as_bytes());
}

#[tokio::test]
async fn im_message_resource_stream_by_query_download_smoke() {
    let body = "resource-bytes";
    let (addr, _handle, _requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Disposition: attachment; filename=\"resource-stream-query.bin\"\r\nContent-Type: application/octet-stream\r\n",
        body,
    )])
    .await;

    let client = client_for(addr);
    let query = message_resource_download_query();
    let mut resp = client
        .im()
        .message_resource
        .get_stream_by_query(&query, &RequestOption::default())
        .await
        .unwrap();

    assert_eq!(resp.file_name.as_deref(), Some("resource-stream-query.bin"));
    assert_eq!(collect_body(&mut resp.body).await, body.as_bytes());
}

#[tokio::test]
async fn im_message_resource_stream_yields_multiple_chunks() {
    let (addr, _handle, requests, release) = mock_server_with_gated_chunked_body(
        200,
        "Content-Disposition: attachment; filename=\"resource-stream.bin\"\r\nContent-Type: application/octet-stream\r\n",
        "resource-",
        vec!["stream-", "bytes"],
    )
    .await;

    let client = client_for(addr);
    let mut resp = open_message_resource_stream(&client).await;

    assert_eq!(resp.file_name.as_deref(), Some("resource-stream.bin"));
    assert_eq!(resp.content_length, None);
    assert_eq!(resp.api_resp.status_code, 200);
    assert!(resp.api_resp.raw_body.is_empty());

    let first = next_body_chunk(&mut resp.body).await;
    assert_eq!(&first[..], b"resource-");

    release.send(()).unwrap();

    let mut data = first.to_vec();
    data.extend_from_slice(&collect_body(&mut resp.body).await);

    assert_eq!(data, b"resource-stream-bytes");

    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/im/v1/messages/msg-1/resources/file-key-1?"));
    assert!(request.contains("type=image"));
}

#[tokio::test]
async fn im_message_resource_stream_retries_non_success_json_token_error() {
    let err_body = r#"{"code":99991663,"msg":"invalid tenant access token"}"#;
    let body = "resource-bytes";
    let (addr, _handle, requests) = mock_server_with_requests(vec![
        http_response(200, r#"{"code":0,"tenant_access_token":"old","expire":7200}"#),
        http_response(401, err_body),
        http_response(200, r#"{"code":0,"tenant_access_token":"new","expire":7200}"#),
        http_response_with_headers(
            200,
            "Content-Disposition: attachment; filename=\"resource-stream.bin\"\r\nContent-Type: application/octet-stream\r\n",
            body,
        ),
    ])
    .await;

    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let mut resp = open_message_resource_stream(&client).await;

    assert_eq!(resp.file_name.as_deref(), Some("resource-stream.bin"));
    assert_eq!(resp.content_length, Some(body.len() as u64));
    assert_eq!(resp.api_resp.status_code, 200);

    assert_eq!(collect_body(&mut resp.body).await, body.as_bytes());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[0].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    assert!(requests[1].contains("authorization: Bearer old\r\n"));
    assert!(requests[2].starts_with("POST /open-apis/auth/v3/tenant_access_token/internal "));
    assert!(requests[3].contains("authorization: Bearer new\r\n"));
}

#[tokio::test]
async fn im_message_resource_stream_returns_token_rejection_without_credentials() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        http_response(
            401,
            r#"{"code":99991663,"msg":"invalid tenant access token"}"#,
        ),
        http_response(200, "unexpected replay"),
    ])
    .await;
    let client = client_for(addr);
    let error = client
        .im()
        .message_resource
        .get_stream_by_query(
            &message_resource_download_query(),
            &RequestOption::default(),
        )
        .await
        .unwrap_err();
    assert!(
        matches!(error, larksuite_oapi_sdk_rs::LarkError::Api(error) if error.code == 99991663)
    );
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn im_message_resource_stream_replays_non_success_json_body() {
    let body = r#"{"code":123,"msg":"bad request"}"#;
    let (addr, _handle, _requests) =
        mock_server_with_requests(vec![http_response(400, body)]).await;

    let client = client_for(addr);
    let mut resp = open_message_resource_stream(&client).await;

    assert_eq!(resp.file_name, None);
    assert_eq!(resp.content_length, Some(body.len() as u64));
    assert_eq!(resp.api_resp.status_code, 400);
    assert!(resp.api_resp.check_status().is_err());
    assert_eq!(resp.api_resp.raw_body, body.as_bytes());
    assert_eq!(collect_body(&mut resp.body).await, body.as_bytes());
}

#[tokio::test]
async fn im_message_resource_stream_json_without_disposition_does_not_prebuffer() {
    let (addr, _handle, _requests, release) = mock_server_with_gated_chunked_body(
        200,
        "Content-Type: application/json\r\n",
        "{\"partial\":",
        vec!["\"body\"}"],
    )
    .await;

    let client = client_for(addr);
    let mut resp = open_message_resource_stream(&client).await;

    resp.api_resp.check_status().unwrap();
    assert_eq!(resp.file_name, None);
    assert_eq!(resp.content_length, None);
    assert!(resp.api_resp.raw_body.is_empty());

    let first = next_body_chunk(&mut resp.body).await;
    assert_eq!(&first[..], b"{\"partial\":");

    release.send(()).unwrap();

    let mut data = first.to_vec();
    data.extend_from_slice(&collect_body(&mut resp.body).await);
    assert_eq!(data, br#"{"partial":"body"}"#);
}

#[tokio::test]
async fn im_message_resource_stream_json_file_with_disposition_does_not_prebuffer() {
    let (addr, _handle, _requests, release) = mock_server_with_gated_body(
        200,
        "Content-Disposition: attachment; filename=\"resource.json\"\r\nContent-Type: application/json\r\n",
        "{\"partial\":",
        vec!["\"body\"}"],
    )
    .await;

    let client = client_for(addr);
    let mut resp = open_message_resource_stream(&client).await;

    assert_eq!(resp.file_name.as_deref(), Some("resource.json"));
    assert_eq!(
        resp.content_length,
        Some(br#"{"partial":"body"}"#.len() as u64)
    );
    assert!(resp.api_resp.raw_body.is_empty());

    let first = next_body_chunk(&mut resp.body).await;
    assert_eq!(&first[..], b"{\"partial\":");

    release.send(()).unwrap();

    let mut data = first.to_vec();
    data.extend_from_slice(&collect_body(&mut resp.body).await);
    assert_eq!(data, br#"{"partial":"body"}"#);
}

#[tokio::test]
async fn im_file_download_smoke() {
    let body = "file-bytes";
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Disposition: attachment; filename=\"im-file.bin\"\r\nContent-Type: application/octet-stream\r\n",
        body,
    )])
    .await;

    let client = client_for(addr);
    let resp = client
        .im()
        .file
        .get("file-key-1", &RequestOption::default())
        .await
        .unwrap();

    assert_eq!(resp.file_name.as_deref(), Some("im-file.bin"));
    assert_eq!(resp.data, body.as_bytes());
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/im/v1/files/file-key-1"));
}

#[tokio::test]
async fn im_image_download_smoke() {
    let body = "image-bytes";
    let (addr, _handle, requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Disposition: attachment; filename=\"image.bin\"\r\nContent-Type: application/octet-stream\r\n",
        body,
    )])
    .await;

    let client = client_for(addr);
    let resp = client
        .im()
        .image
        .get("image-key-1", &RequestOption::default())
        .await
        .unwrap();

    assert_eq!(resp.file_name.as_deref(), Some("image.bin"));
    assert_eq!(resp.data, body.as_bytes());
    let request = requests.lock().unwrap().join("\n");
    assert!(request.contains("GET /open-apis/im/v1/images/image-key-1"));
}

#[tokio::test]
async fn im_download_ids_are_encoded_as_individual_raw_path_segments() {
    let reply =
        http_response_with_headers(200, "Content-Type: application/octet-stream\r\n", "data");
    let (addr, _server, requests) = mock_server_with_requests(vec![reply; 4]).await;
    let client = client_for(addr);
    let option = RequestOption::default();
    let im = client.im();
    let key = "a/b %2F中?#";
    let query = GetMessageResourceDownloadQuery::new("m/中 1%", key, "image");
    im.message_resource
        .get_by_query(&query, &option)
        .await
        .unwrap();
    let mut streamed = im
        .message_resource
        .get_stream_by_query(&query, &option)
        .await
        .unwrap();
    assert_eq!(collect_body(&mut streamed.body).await, b"data");
    im.file.get(key, &option).await.unwrap();
    im.image.get(key, &option).await.unwrap();

    let encoded = "a%2Fb%20%252F%E4%B8%AD%3F%23";
    let resource = format!(
        "GET /open-apis/im/v1/messages/m%2F%E4%B8%AD%201%25/resources/{encoded}?type=image HTTP/1.1"
    );
    let requests = requests.lock().unwrap();
    let lines: Vec<_> = requests
        .iter()
        .map(|request| request.lines().next().unwrap())
        .collect();
    assert_eq!(
        lines,
        [
            resource.clone(),
            resource,
            format!("GET /open-apis/im/v1/files/{encoded} HTTP/1.1"),
            format!("GET /open-apis/im/v1/images/{encoded} HTTP/1.1"),
        ]
    );
}
