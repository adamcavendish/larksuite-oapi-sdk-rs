use std::io::{self, ErrorKind};
use std::sync::{Arc, Mutex, Once};

use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tracing_subscriber::fmt::MakeWriter;

/// Capture diagnostics on a current-thread runtime until the guard drops.
#[allow(dead_code)]
pub fn capture_debug_logs(logs: &'static Mutex<Vec<u8>>) -> tracing::subscriber::DefaultGuard {
    // A parallel test can register shared callsites before this thread emits
    // anything. Keep them enabled globally and record only this thread's events.
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        tracing::subscriber::set_global_default(tracing_subscriber::registry()).unwrap();
    });
    tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || logs.make_writer())
            .finish(),
    )
}

/// Explicit identity for loopback clients with managed tokens disabled.
#[allow(dead_code)]
pub fn tenant_option() -> larksuite_oapi_sdk_rs::RequestOption {
    larksuite_oapi_sdk_rs::RequestOption {
        tenant_access_token: Some("tenant-token".to_owned()),
        ..Default::default()
    }
}

/// Read one buffered HTTP/1.1 request, including its Content-Length body.
pub async fn read_request(connection: &mut (impl AsyncBufRead + Unpin)) -> io::Result<String> {
    let (mut request, body) = read_request_parts(connection).await?;
    request.push_str(&String::from_utf8_lossy(&body));
    Ok(request)
}

/// Keep the unmodified request body for binary and multipart assertions.
pub async fn read_request_parts(
    connection: &mut (impl AsyncBufRead + Unpin),
) -> io::Result<(String, Vec<u8>)> {
    let mut request = String::new();
    loop {
        let previous_length = request.len();
        if connection.read_line(&mut request).await? == 0 {
            return Err(io::Error::new(
                ErrorKind::UnexpectedEof,
                "incomplete request headers",
            ));
        }
        if &request[previous_length..] == "\r\n" {
            break;
        }
    }
    let content_length = request
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map_or(Ok(0), |(_, value)| value.trim().parse::<usize>())
        .map_err(|error| io::Error::new(ErrorKind::InvalidData, error))?;
    let mut body = vec![0; content_length];
    connection.read_exact(&mut body).await?;
    Ok((request, body))
}

/// Spawn a TCP listener that returns canned HTTP responses.
/// Each accepted connection reads one request then writes the response from
/// `responses` in order. If responses run out, the last one is reused.
#[allow(dead_code)]
pub async fn mock_server(
    responses: Vec<String>,
) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let responses = Arc::new(responses);
    let counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));

    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let responses = Arc::clone(&responses);
            let counter = Arc::clone(&counter);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let _ = stream.read(&mut buf).await;

                let idx = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let resp_idx = idx.min(responses.len() - 1);
                let _ = stream.write_all(responses[resp_idx].as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    (addr, handle)
}

#[allow(dead_code)]
pub async fn mock_server_with_requests(
    responses: Vec<String>,
) -> (
    std::net::SocketAddr,
    tokio::task::JoinHandle<()>,
    Arc<Mutex<Vec<String>>>,
) {
    mock_server_with_binary_responses(responses.into_iter().map(String::into_bytes).collect()).await
}

#[allow(dead_code)]
pub async fn mock_server_with_binary_responses(
    responses: Vec<Vec<u8>>,
) -> (
    std::net::SocketAddr,
    tokio::task::JoinHandle<()>,
    Arc<Mutex<Vec<String>>>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let responses = Arc::new(responses);
    let counter = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let requests = Arc::new(Mutex::new(Vec::new()));

    let handle = tokio::spawn({
        let requests = Arc::clone(&requests);
        async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let responses = Arc::clone(&responses);
                let counter = Arc::clone(&counter);
                let requests = Arc::clone(&requests);
                tokio::spawn(async move {
                    let Ok(request) = read_request(&mut BufReader::new(&mut stream)).await else {
                        return;
                    };
                    requests.lock().unwrap().push(request);

                    let idx = counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let resp_idx = idx.min(responses.len() - 1);
                    let _ = stream.write_all(&responses[resp_idx]).await;
                    let _ = stream.shutdown().await;
                });
            }
        }
    });

    (addr, handle, requests)
}

#[allow(dead_code)]
pub async fn mock_server_with_gated_body(
    status: u16,
    headers: &str,
    first_chunk: &str,
    rest_chunks: Vec<&'static str>,
) -> (
    std::net::SocketAddr,
    tokio::task::JoinHandle<()>,
    Arc<Mutex<Vec<String>>>,
    tokio::sync::oneshot::Sender<()>,
) {
    mock_server_with_gated_body_framing(
        status,
        headers,
        first_chunk,
        rest_chunks,
        GatedBodyFraming::ContentLength,
    )
    .await
}

#[allow(dead_code)]
pub async fn mock_server_with_gated_chunked_body(
    status: u16,
    headers: &str,
    first_chunk: &str,
    rest_chunks: Vec<&'static str>,
) -> (
    std::net::SocketAddr,
    tokio::task::JoinHandle<()>,
    Arc<Mutex<Vec<String>>>,
    tokio::sync::oneshot::Sender<()>,
) {
    mock_server_with_gated_body_framing(
        status,
        headers,
        first_chunk,
        rest_chunks,
        GatedBodyFraming::Chunked,
    )
    .await
}

#[derive(Clone, Copy)]
enum GatedBodyFraming {
    ContentLength,
    Chunked,
}

impl GatedBodyFraming {
    fn response_head(self, status: u16, headers: &str, content_length: usize) -> String {
        match self {
            Self::ContentLength => {
                format!("HTTP/1.1 {status} OK\r\n{headers}Content-Length: {content_length}\r\n\r\n")
            }
            Self::Chunked => {
                format!("HTTP/1.1 {status} OK\r\n{headers}Transfer-Encoding: chunked\r\n\r\n")
            }
        }
    }

    async fn write_chunk(
        self,
        stream: &mut tokio::net::TcpStream,
        chunk: &[u8],
    ) -> std::io::Result<()> {
        match self {
            Self::ContentLength => stream.write_all(chunk).await,
            Self::Chunked => write_chunk(stream, chunk).await,
        }
    }

    async fn finish(self, stream: &mut tokio::net::TcpStream) -> std::io::Result<()> {
        if matches!(self, Self::Chunked) {
            stream.write_all(b"0\r\n\r\n").await?;
        }
        Ok(())
    }
}

async fn mock_server_with_gated_body_framing(
    status: u16,
    headers: &str,
    first_chunk: &str,
    rest_chunks: Vec<&'static str>,
    framing: GatedBodyFraming,
) -> (
    std::net::SocketAddr,
    tokio::task::JoinHandle<()>,
    Arc<Mutex<Vec<String>>>,
    tokio::sync::oneshot::Sender<()>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let first_chunk = first_chunk.as_bytes().to_vec();
    let rest_chunks = rest_chunks
        .into_iter()
        .map(|chunk| chunk.as_bytes().to_vec())
        .collect::<Vec<_>>();
    let content_length = first_chunk.len() + rest_chunks.iter().map(Vec::len).sum::<usize>();
    let headers = headers.to_string();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (release, wait_for_release) = tokio::sync::oneshot::channel();

    let handle = tokio::spawn({
        let requests = Arc::clone(&requests);
        async move {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };

            let mut buf = vec![0u8; 8192];
            let Ok(n) = stream.read(&mut buf).await else {
                return;
            };
            let request = String::from_utf8_lossy(&buf[..n]).to_string();
            requests.lock().unwrap().push(request);

            let head = framing.response_head(status, &headers, content_length);
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = framing.write_chunk(&mut stream, &first_chunk).await;
            let _ = stream.flush().await;

            let _ = wait_for_release.await;

            for chunk in rest_chunks.iter() {
                let _ = framing.write_chunk(&mut stream, chunk).await;
            }
            let _ = framing.finish(&mut stream).await;
            let _ = stream.shutdown().await;
        }
    });

    (addr, handle, requests, release)
}

async fn write_chunk(stream: &mut tokio::net::TcpStream, chunk: &[u8]) -> std::io::Result<()> {
    let size = format!("{:X}\r\n", chunk.len());
    stream.write_all(size.as_bytes()).await?;
    stream.write_all(chunk).await?;
    stream.write_all(b"\r\n").await
}

#[allow(dead_code)]
pub fn success(data: Value) -> String {
    http_response(200, &json!({"code":0,"data":data}).to_string())
}

/// Check the request line, bearer token and optional JSON body.
#[allow(dead_code)]
pub fn check(request: &str, target: &str, token: &str, expected: Option<Value>) {
    let (headers, body) = request.split_once("\r\n\r\n").unwrap();
    assert_eq!(
        headers.lines().next().unwrap(),
        format!("{target} HTTP/1.1")
    );
    assert!(
        headers
            .lines()
            .any(|line| line == format!("authorization: Bearer {token}"))
    );
    match expected {
        Some(value) => assert_eq!(serde_json::from_str::<Value>(body).unwrap(), value),
        None => assert!(body.is_empty()),
    }
}

pub fn http_response(status: u16, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[allow(dead_code)]
pub fn http_response_with_headers(status: u16, headers: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} OK\r\n{headers}Content-Length: {}\r\n\r\n{body}",
        body.len()
    )
}
