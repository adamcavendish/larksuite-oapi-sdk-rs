mod common;

use common::{http_response, mock_server_with_requests};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[tokio::test]
async fn mock_captures_a_request_larger_than_its_read_buffer() {
    let (addr, handle, requests) = mock_server_with_requests(vec![http_response(200, "{}")]).await;
    let mut connection = TcpStream::connect(addr).await.unwrap();
    let body = "x".repeat(16 * 1024);
    let header = format!(
        "POST /test HTTP/1.1\r\nHost: localhost\r\ncontent-length: {}\r\n\r\n",
        body.len()
    );
    connection.write_all(header.as_bytes()).await.unwrap();
    connection.write_all(body.as_bytes()).await.unwrap();

    let mut response = Vec::new();
    connection.read_to_end(&mut response).await.unwrap();
    assert!(response.starts_with(b"HTTP/1.1 200"));
    assert_eq!(requests.lock().unwrap().as_slice(), &[header + &body]);
    handle.abort();
}
