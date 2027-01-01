use std::sync::LazyLock;
use std::time::Duration;

use super::prelude::*;
use larksuite_oapi_sdk_rs::id::{FileKey, ImageKey, MessageId};
use larksuite_oapi_sdk_rs::service::common::{DownloadBody, DownloadStreamResp};
use larksuite_oapi_sdk_rs::service::im::{
    CompleteDownloadOptions, CompleteMessageResourceStream, Destination,
    MessageResourceDownloadFailure as Failure, OutboundContent, SendMessage,
};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError};

// ── IM ──

fn message_resource_download_query() -> GetMessageResourceDownloadQuery<'static> {
    static MESSAGE: LazyLock<MessageId> = LazyLock::new(|| "msg-1".parse().unwrap());
    static IMAGE: LazyLock<ImageKey> = LazyLock::new(|| "file-key-1".parse().unwrap());
    GetMessageResourceDownloadQuery::image(&MESSAGE, &IMAGE)
}

async fn open_message_resource_stream(
    client: &LarkClient,
    option: &RequestOption,
) -> DownloadStreamResp {
    let query = message_resource_download_query();
    tokio::time::timeout(
        Duration::from_secs(1),
        client
            .im()
            .message_resource
            .get_stream_by_query(&query, option),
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
        .get(
            message_resource_download_query().message_id,
            message_resource_download_query().key,
            &download_user(),
        )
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
            .get(&"key".parse().unwrap(), &download_user())
            .await
            .unwrap();
        assert_eq!(buffered.api_resp.status_code, status);
        assert!(buffered.api_resp.check_status().is_err());
        assert_eq!(buffered.data, body.as_bytes());

        let mut streamed = open_message_resource_stream(&client, &download_user()).await;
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
    let mut resp = open_message_resource_stream(&client, &download_user()).await;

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
        .get_stream_by_query(&query, &download_user())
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
    let mut resp = open_message_resource_stream(&client, &download_user()).await;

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
    let mut resp = open_message_resource_stream(&client, &RequestOption::default()).await;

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
async fn im_message_resource_stream_does_not_replace_a_rejected_explicit_token() {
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
        .get_stream_by_query(&message_resource_download_query(), &download_user())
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
    let mut resp = open_message_resource_stream(&client, &download_user()).await;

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
    let mut resp = open_message_resource_stream(&client, &download_user()).await;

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
    let mut resp = open_message_resource_stream(&client, &download_user()).await;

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
        .get(&"file-key-1".parse().unwrap(), &download_user())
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
        .get(&"image-key-1".parse().unwrap(), &download_user())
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
    let option = download_user();
    let im = client.im();
    let key = "a/b %2F中?#";
    let message = "m/中 1%".parse().unwrap();
    let image = key.parse().unwrap();
    let query = GetMessageResourceDownloadQuery::image(&message, &image);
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
    im.file.get(&key.parse().unwrap(), &option).await.unwrap();
    im.image.get(&image, &option).await.unwrap();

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

fn file_query() -> GetMessageResourceDownloadQuery<'static> {
    static MESSAGE: LazyLock<MessageId> = LazyLock::new(|| "msg/1".parse().unwrap());
    static FILE: LazyLock<FileKey> = LazyLock::new(|| "private-key".parse().unwrap());
    GetMessageResourceDownloadQuery::file(&MESSAGE, &FILE)
}

fn download_user() -> RequestOption {
    RequestOption {
        user_access_token: Some("download-user".into()),
        ..Default::default()
    }
}

fn part(range: &str, headers: &str, body: &str) -> String {
    http_response_with_headers(
        206,
        &format!("Content-Range: bytes {range}\r\n{headers}"),
        body,
    )
}

async fn open_file<'a>(
    client: &'a LarkClient,
    option: &RequestOption,
) -> Result<CompleteMessageResourceStream<'a>, LarkError> {
    client
        .im()
        .message_resource
        .get_complete_stream_by_query(&file_query(), option)
        .await
}

async fn collect_file(
    stream: &mut CompleteMessageResourceStream<'_>,
) -> Result<Vec<u8>, LarkError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next_chunk().await? {
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

#[tokio::test]
async fn complete_ranges_use_total_length_and_pull_only_on_demand() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        part(
            "0-2/8",
            "Content-Disposition: attachment; filename=first.bin\r\nETag: W/\"weak\"\r\n",
            "abc",
        ),
        part("3-7/8", "", "defgh"),
    ])
    .await;
    tokio::spawn(async move {
        let client = client_for(addr);
        let option = download_user();
        let mut stream = open_file(&client, &option).await.unwrap();
        assert_eq!(stream.content_length(), Some(8));
        assert_eq!(stream.file_name(), Some("first.bin"));
        assert_eq!(stream.next_chunk().await.unwrap().unwrap(), "abc");
        tokio::task::yield_now().await;
        assert_eq!(requests.lock().unwrap().len(), 1);
        assert_eq!(collect_file(&mut stream).await.unwrap(), b"defgh");
        assert!(stream.next_chunk().await.unwrap().is_none());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].contains("range: bytes=0-33554431\r\n"));
        assert!(requests[1].contains("range: bytes=3-7\r\n"));
        for request in requests.iter() {
            assert!(request.starts_with(
                "GET /open-apis/im/v1/messages/msg%2F1/resources/private-key?type=file "
            ));
            assert!(request.contains("accept-encoding: identity\r\n"));
            assert!(request.contains("authorization: Bearer download-user\r\n"));
            assert!(!request.contains("if-range:"));
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn complete_resumes_a_truncated_range_with_the_original_validator() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        "HTTP/1.1 206 OK\r\nContent-Range: bytes 0-7/8\r\nETag: \"v1\"\r\nContent-Length: 8\r\n\r\nabc".into(),
        part("3-7/8", "ETag: \"v1\"\r\n", "defgh"),
    ]).await;
    let client = client_for(addr);
    let option = download_user();
    let mut stream = open_file(&client, &option).await.unwrap();
    assert_eq!(collect_file(&mut stream).await.unwrap(), b"abcdefgh");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("range: bytes=3-7\r\n"));
    assert!(requests[1].contains("if-range: \"v1\"\r\n"));
}

#[tokio::test]
async fn complete_can_resume_once_without_retrying_other_requests() {
    let truncated = "HTTP/1.1 206 OK\r\nContent-Range: bytes 0-7/8\r\nETag: \"v1\"\r\nContent-Length: 8\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nabc";
    let (addr, _server, requests) = mock_server_with_requests(vec![
        truncated.into(),
        part(
            "3-7/8",
            "ETag: \"v1\"\r\nContent-Type: application/octet-stream\r\n",
            "defgh",
        ),
        truncated.into(),
        http_response(504, "{}"),
        http_response(200, r#"{"code":0,"data":{}}"#),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .max_attempts(1)
        .build()
        .unwrap();
    let user = download_user();
    let mut stream = client
        .im()
        .message_resource
        .get_complete_stream_with_options(
            &file_query(),
            &user,
            &CompleteDownloadOptions::default().max_resume_attempts(1),
        )
        .await
        .unwrap();
    assert_eq!(stream.content_type(), Some("text/plain; charset=utf-8"));
    assert_eq!(collect_file(&mut stream).await.unwrap(), b"abcdefgh");
    assert_eq!(stream.content_type(), Some("text/plain; charset=utf-8"));

    let mut other = open_file(&client, &user).await.unwrap();
    let err = collect_file(&mut other).await.unwrap_err();
    assert_eq!(
        err.message_resource_download_failure(),
        Some(&Failure::Interrupted)
    );
    let reply = SendMessage::new(
        Destination::reply(&"msg".parse().unwrap()),
        OutboundContent::text("received"),
    )
    .uuid("one-reply");
    assert!(matches!(
        client.im().message.send(&reply, &user).await,
        Err(LarkError::Transport(
            larksuite_oapi_sdk_rs::TransportError::Status { status: 504, .. }
        ))
    ));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests[1].contains("range: bytes=3-7\r\n"));
    assert!(requests[1].contains("if-range: \"v1\"\r\n"));
    assert!(requests[1].contains("authorization: Bearer download-user\r\n"));
    assert!(requests[3].starts_with("POST /open-apis/im/v1/messages/msg/reply "));
}

#[tokio::test]
async fn complete_resume_budget_spans_parts_but_excludes_normal_continuations() {
    let interrupted = |range: &str, body: &str| {
        format!(
            "HTTP/1.1 206 OK\r\nContent-Range: bytes {range}\r\nContent-Length: 2\r\n\r\n{body}"
        )
    };
    for (limit, count) in [(Some(0), 2), (Some(1), 4), (None, 5)] {
        let (addr, _server, requests) = mock_server_with_requests(vec![
            part("0-0/5", "", "a"),
            interrupted("1-2/5", "b"),
            part("2-2/5", "Content-Type: text/plain\r\n", "c"),
            interrupted("3-4/5", "d"),
            part("4-4/5", "", "e"),
        ])
        .await;
        let client = client_for(addr);
        let mut options = CompleteDownloadOptions::default();
        if let Some(limit) = limit {
            options = options.max_resume_attempts(limit);
        }
        let mut stream = client
            .im()
            .message_resource
            .get_complete_stream_with_options(&file_query(), &download_user(), &options)
            .await
            .unwrap();
        let result = collect_file(&mut stream).await;
        if limit.is_some() {
            assert_eq!(
                result.unwrap_err().message_resource_download_failure(),
                Some(&Failure::Interrupted)
            );
        } else {
            assert_eq!(result.unwrap(), b"abcde");
        }
        assert_eq!(stream.content_type(), None);
        assert_eq!(requests.lock().unwrap().len(), count);
    }
}

#[tokio::test]
async fn complete_exposes_content_type_before_reading_a_json_attachment() {
    let (addr, _server, requests, release) = mock_server_with_gated_body(
        200,
        "Content-Type: application/json\r\n",
        "",
        vec![r#"{"code":230001,"msg":"fixture"}"#],
    )
    .await;
    let client = client_for(addr);
    let mut stream =
        tokio::time::timeout(Duration::from_secs(2), open_file(&client, &download_user()))
            .await
            .unwrap()
            .unwrap();
    assert_eq!(stream.file_name(), None);
    assert_eq!(stream.content_type(), Some("application/json"));
    assert_eq!(stream.content_length(), Some(31));
    release.send(()).unwrap();
    assert_eq!(
        collect_file(&mut stream).await.unwrap(),
        br#"{"code":230001,"msg":"fixture"}"#
    );
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn complete_ignores_ambiguous_content_types_without_rejecting_the_file() {
    for headers in [
        "Content-Type:\r\n",
        "Content-Type: application/json\r\nContent-Type: text/plain\r\n",
        "Content-Type: application/octet-stream; name=文件\r\n",
    ] {
        let (addr, _server, _) =
            mock_server_with_requests(vec![http_response_with_headers(200, headers, "abc")]).await;
        let client = client_for(addr);
        let mut stream = open_file(&client, &download_user()).await.unwrap();
        assert_eq!(stream.content_type(), None);
        assert_eq!(collect_file(&mut stream).await.unwrap(), b"abc");
    }
}

#[tokio::test]
async fn complete_accepts_full_json_attachments_and_falls_back_only_on_the_probe() {
    let body = r#"{"code":99991663,"msg":"an attachment"}"#;
    for (kind, status) in [("file", 200), ("file", 400), ("file", 416), ("image", 200)] {
        let mut replies = Vec::new();
        if status != 200 {
            replies.push(http_response_with_headers(
                status,
                "Content-Type: text/plain\r\n",
                "unsupported",
            ));
        }
        replies.push(http_response(200, body));
        let (addr, _server, requests) = mock_server_with_requests(replies).await;
        let client = client_for(addr);
        let option = RequestOption {
            tenant_access_token: Some("tenant".into()),
            ..Default::default()
        };
        let message = "m".parse().unwrap();
        let file = "k".parse().unwrap();
        let image = "k".parse().unwrap();
        let query = if kind == "file" {
            GetMessageResourceDownloadQuery::file(&message, &file)
        } else {
            GetMessageResourceDownloadQuery::image(&message, &image)
        };
        let mut stream = client
            .im()
            .message_resource
            .get_complete_stream_by_query(&query, &option)
            .await
            .unwrap();
        assert_eq!(stream.content_type(), Some("application/json"));
        assert_eq!(collect_file(&mut stream).await.unwrap(), body.as_bytes());
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), if status == 200 { 1 } else { 2 });
        for (index, request) in requests.iter().enumerate() {
            assert_eq!(
                request.contains("range: bytes="),
                kind == "file" && index == 0
            );
            assert!(request.contains("accept-encoding: identity"));
        }
    }
}

#[tokio::test]
async fn complete_rejects_unexpected_partial_and_inconsistent_responses_before_delivery() {
    for (query, replies, expected) in [
        (
            message_resource_download_query(),
            vec![part("0-2/8", "", "abc")],
            Failure::UnexpectedStatus,
        ),
        (
            file_query(),
            vec![http_response(416, ""), part("0-2/8", "", "abc")],
            Failure::UnexpectedStatus,
        ),
        (
            file_query(),
            vec![http_response(206, "abc")],
            Failure::InvalidRange,
        ),
        (
            file_query(),
            vec![part("4-7/8", "", "efgh")],
            Failure::InvalidRange,
        ),
        (
            file_query(),
            vec![part("0-7/8", "", "abc")],
            Failure::LengthMismatch,
        ),
        (
            file_query(),
            vec![part("0-2/*", "", "abc")],
            Failure::InvalidRange,
        ),
        (
            file_query(),
            vec![part("0-3/3", "", "abcd")],
            Failure::InvalidRange,
        ),
        (
            file_query(),
            vec![part("0-33554432/33554433", "", "a")],
            Failure::InvalidRange,
        ),
        (
            file_query(),
            vec![part("0-2/8", "Content-Encoding: gzip\r\n", "abc")],
            Failure::UnsupportedEncoding,
        ),
    ] {
        let count = replies.len();
        let (addr, _server, requests) = mock_server_with_requests(replies).await;
        let error = client_for(addr)
            .im()
            .message_resource
            .get_complete_stream_by_query(&query, &download_user())
            .await
            .err()
            .unwrap();
        assert_eq!(error.message_resource_download_failure(), Some(&expected));
        assert_eq!(requests.lock().unwrap().len(), count);
    }
}

#[tokio::test]
async fn complete_validates_continuations_and_skips_the_prefix_of_a_full_response() {
    let tag = "ETag: \"private-etag\"\r\n";
    let changed = Failure::RepresentationChanged;
    for (followup, expected) in [
        (part("3-7/9", tag, "defgh"), Some(&changed)),
        (part("3-7/8", "", "defgh"), Some(&changed)),
        (
            part("3-7/8", "ETag: \"changed\"\r\n", "defgh"),
            Some(&changed),
        ),
        (part("2-7/8", tag, "cdefgh"), Some(&Failure::InvalidRange)),
        (
            http_response_with_headers(200, tag, "short"),
            Some(&changed),
        ),
        (http_response(200, "abcdefgh"), Some(&changed)),
        (http_response(416, ""), Some(&Failure::UnexpectedStatus)),
        (http_response_with_headers(200, tag, "abcdefgh"), None),
    ] {
        let (addr, _server, requests) =
            mock_server_with_requests(vec![part("0-2/8", tag, "abc"), followup]).await;
        let client = client_for(addr);
        let option = download_user();
        let mut stream = open_file(&client, &option).await.unwrap();
        assert_eq!(stream.next_chunk().await.unwrap().unwrap(), "abc");
        let result = collect_file(&mut stream).await;
        if let Some(reason) = expected {
            let error = result.unwrap_err();
            assert_eq!(error.message_resource_download_failure(), Some(reason));
            assert!(!format!("{error:?} {error}").contains("private-"));
        } else {
            assert_eq!(result.unwrap(), b"defgh");
        }
        assert_eq!(requests.lock().unwrap().len(), 2);
    }
}

#[tokio::test]
async fn complete_refreshes_rejected_credentials_on_the_same_range() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"old","expire":7200}"#,
        ),
        part("0-2/8", "", "abc"),
        http_response(401, r#"{"code":99991663,"msg":"expired"}"#),
        http_response(
            200,
            r#"{"code":0,"tenant_access_token":"new","expire":7200}"#,
        ),
        part("3-7/8", "", "defgh"),
    ])
    .await;
    let client = LarkClient::builder("app", "secret")
        .base_url(format!("http://{addr}"))
        .build()
        .unwrap();
    let option = RequestOption::default();
    let mut stream = open_file(&client, &option).await.unwrap();
    assert_eq!(collect_file(&mut stream).await.unwrap(), b"abcdefgh");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 5);
    for (index, token) in [(2, "old"), (4, "new")] {
        assert!(requests[index].contains("range: bytes=3-7\r\n"));
        assert!(requests[index].contains(&format!("authorization: Bearer {token}\r\n")));
    }
}

#[tokio::test]
async fn complete_does_not_follow_redirects() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        http_response_with_headers(302, "Location: /private-redirect\r\n", ""),
        http_response(200, "unexpected"),
    ])
    .await;
    let err = open_file(&client_for(addr), &download_user())
        .await
        .err()
        .unwrap();
    assert!(matches!(
        err,
        LarkError::Transport(larksuite_oapi_sdk_rs::TransportError::Status { status: 302, .. })
    ));
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn complete_stream_rejects_invalid_options_before_io() {
    let (addr, _server, requests) = mock_server_with_requests(vec![http_response(200, "")]).await;
    let client = client_for(addr);
    for name in [
        "range",
        "if-range",
        "accept-encoding",
        "authorization",
        "dpop",
    ] {
        let mut headers = http::HeaderMap::new();
        headers.insert(name, http::HeaderValue::from_static("private-value"));
        let configured = LarkClient::builder("app", "secret")
            .base_url(format!("http://{addr}"))
            .default_headers(headers.clone())
            .build()
            .unwrap();
        let option = RequestOption {
            headers: Some(headers),
            ..download_user()
        };
        assert!(matches!(
            open_file(&client, &option).await,
            Err(LarkError::IllegalParam(_))
        ));
        assert!(matches!(
            open_file(&configured, &download_user()).await,
            Err(LarkError::IllegalParam(_))
        ));
    }
    assert!("..".parse::<MessageId>().is_err());
    assert!(" ".parse::<FileKey>().is_err());
    assert!(".".parse::<ImageKey>().is_err());
    assert!(matches!(
        open_file(&client, &RequestOption::default()).await,
        Err(LarkError::IllegalParam(_))
    ));
    assert!(requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn complete_yields_before_eof_and_rejects_excess_chunked_bytes() {
    let (addr, _server, requests, release) = mock_server_with_gated_chunked_body(
        206,
        "Content-Range: bytes 0-2/3\r\n",
        "abc",
        vec!["excess"],
    )
    .await;
    let client = client_for(addr);
    let option = download_user();
    let mut stream = open_file(&client, &option).await.unwrap();
    let first = tokio::time::timeout(Duration::from_secs(2), stream.next_chunk())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(first, "abc");
    release.send(()).unwrap();
    assert!(matches!(
        stream.next_chunk().await,
        Err(LarkError::MessageResourceDownload {
            reason: Failure::LengthMismatch,
            ..
        })
    ));
    assert_eq!(requests.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn complete_stops_on_drop_or_exhausted_body_retries() {
    let empty = "HTTP/1.1 206 OK\r\nContent-Range: bytes 0-2/3\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n";
    for cancel in [true, false] {
        let (addr, _server, requests) = mock_server_with_requests(vec![empty.into()]).await;
        let client = client_for(addr);
        let option = download_user();
        let mut stream = open_file(&client, &option).await.unwrap();
        if cancel {
            tokio::time::pause();
            assert!(
                tokio::time::timeout(Duration::from_millis(30), stream.next_chunk())
                    .await
                    .is_err()
            );
            drop(stream);
            tokio::time::advance(Duration::from_secs(1)).await;
            tokio::task::yield_now().await;
            tokio::time::resume();
            assert_eq!(requests.lock().unwrap().len(), 1);
        } else {
            assert!(matches!(
                stream.next_chunk().await,
                Err(LarkError::MessageResourceDownload {
                    reason: Failure::Interrupted,
                    ..
                })
            ));
            assert_eq!(requests.lock().unwrap().len(), 2);
        }
    }
}

#[tokio::test]
async fn complete_limits_the_number_of_undersized_parts() {
    let replies = (0..65)
        .map(|i| part(&format!("{i}-{i}/65"), "", "x"))
        .collect();
    let (addr, _server, requests) = mock_server_with_requests(replies).await;
    let client = client_for(addr);
    let option = download_user();
    let mut stream = open_file(&client, &option).await.unwrap();
    assert!(matches!(
        collect_file(&mut stream).await,
        Err(LarkError::MessageResourceDownload {
            reason: Failure::ResponseLimit,
            ..
        })
    ));
    assert_eq!(requests.lock().unwrap().len(), 64);
}

#[tokio::test]
async fn complete_stops_reading_oversized_error_bodies() {
    let (addr, _server, _, _release) = mock_server_with_gated_chunked_body(
        403,
        "Content-Type: application/json\r\nX-Request-Id: diagnostic-id\r\n",
        &"x".repeat(65536),
        vec!["private-tail"],
    )
    .await;
    let client = client_for(addr);
    let option = download_user();
    let error = tokio::time::timeout(Duration::from_secs(2), open_file(&client, &option))
        .await
        .unwrap()
        .err()
        .unwrap();
    assert!(
        matches!(error, LarkError::MessageResourceDownload {reason: Failure::UnexpectedStatus, status: 403, log_id: Some(id)} if id == "diagnostic-id")
    );
}

#[tokio::test]
async fn complete_collects_the_original_bytes_and_headers_across_ranges() {
    let (addr,_server,requests)=mock_server_with_requests(vec![
        part("0-1/5","Content-Type: text/plain; charset=utf-8\r\nContent-Disposition: attachment; filename=\"private.txt\"\r\nETag: \"one\"\r\n","ab"),
        part("2-4/5","Content-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"later.bin\"\r\nETag: \"one\"\r\n","cde"),
    ]).await;
    let client = client_for(addr);
    let file = open_file(&client, &download_user())
        .await
        .unwrap()
        .collect_limited(5)
        .await
        .unwrap();
    assert_eq!(file.file_name.as_deref(), Some("private.txt"));
    assert_eq!(
        file.content_type.as_deref(),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(file.content_length, Some(5));
    assert_eq!(file.data, b"abcde");
    assert!(!format!("{file:?}").contains("private"));
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert!(requests[1].contains("if-range: \"one\"\r\n"));
}

#[tokio::test]
async fn complete_collection_rejects_declared_length_before_reading_or_resuming() {
    for (status, headers) in [
        (200, "X-Tt-Logid: known-total\r\n"),
        (
            206,
            "Content-Range: bytes 0-3/100\r\nX-Tt-Logid: known-total\r\n",
        ),
    ] {
        let (addr, _server, requests, _release) =
            mock_server_with_gated_body(status, headers, "", vec!["abcd"]).await;
        let client = client_for(addr);
        let stream = open_file(&client, &download_user()).await.unwrap();
        let error = tokio::time::timeout(Duration::from_secs(2), stream.collect_limited(3))
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(
            error.message_resource_download_failure(),
            Some(&Failure::ByteLimit { max_bytes: 3 })
        );
        assert_eq!(error.status(), Some(status));
        assert_eq!(error.log_id(), Some("known-total"));
        assert_eq!(error.clone(), error);
        assert_ne!(
            error.message_resource_download_failure(),
            Some(&Failure::ByteLimit { max_bytes: 4 })
        );
        assert_ne!(
            error.message_resource_download_failure(),
            Some(&Failure::AllocationFailed)
        );
        assert_eq!(requests.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn complete_collection_waits_for_chunked_eof_and_checks_each_chunk() {
    for limit in [3, 4] {
        let (addr, _server, requests, release) = mock_server_with_gated_chunked_body(
            200,
            "Content-Type: application/json\r\n",
            "abc",
            vec!["d"],
        )
        .await;
        let client = client_for(addr);
        let stream = open_file(&client, &download_user()).await.unwrap();
        assert_eq!(stream.content_length(), None);
        let collect = stream.collect_limited(limit);
        tokio::pin!(collect);
        tokio::select! {
            biased;
            result=&mut collect=>panic!("collection completed before EOF: {result:?}"),
            _=tokio::task::yield_now()=>{}
        }
        release.send(()).unwrap();
        let result = collect.await;
        if limit == 3 {
            assert_eq!(
                result.unwrap_err().message_resource_download_failure(),
                Some(&Failure::ByteLimit { max_bytes: 3 })
            );
        } else {
            let file = result.unwrap();
            assert_eq!(file.content_length, None);
            assert_eq!(file.data, b"abcd");
        }
        assert_eq!(requests.lock().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn complete_collection_never_returns_partial_or_previously_consumed_bytes() {
    let (addr, _server, requests) = mock_server_with_requests(vec![
        part("0-1/4", "ETag: \"original\"\r\n", "ab"),
        part("2-3/4", "ETag: \"different\"\r\n", "cd"),
        part("0-1/4", "", "ab"),
    ])
    .await;
    let client = client_for(addr);
    let error = open_file(&client, &download_user())
        .await
        .unwrap()
        .collect_limited(4)
        .await
        .unwrap_err();
    assert_eq!(
        error.message_resource_download_failure(),
        Some(&Failure::RepresentationChanged)
    );
    let mut stream = open_file(&client, &download_user()).await.unwrap();
    assert_eq!(stream.next_chunk().await.unwrap().unwrap(), "ab");
    let error = stream.collect_limited(4).await.unwrap_err();
    assert!(matches!(error,LarkError::IllegalParam(field) if field.field=="stream"));
    assert_eq!(requests.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn successful_json_attachment_with_a_token_error_code_remains_a_file() {
    let body = r#"{"code":99991663,"msg":"contents of a file"}"#;
    let (addr, _server, requests) = mock_server_with_requests(vec![http_response_with_headers(
        200,
        "Content-Type: application/json\r\n",
        body,
    )])
    .await;
    let client = client_for(addr);
    let query = file_query();
    let option = download_user();
    let buffered = client
        .im()
        .message_resource
        .get_by_query(&query, &option)
        .await
        .unwrap();
    assert_eq!(buffered.data, body.as_bytes());
    let complete = open_file(&client, &option)
        .await
        .unwrap()
        .collect_limited(body.len())
        .await
        .unwrap();
    assert_eq!(complete.data, body.as_bytes());
    assert_eq!(requests.lock().unwrap().len(), 2);
}
