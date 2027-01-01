use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use http::{Method, StatusCode};
use url::Url;

use crate::{ApiResp, LarkError, TimeoutPhase, TransportError};

const SOURCE_URL_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UrlSafety {
    PublicOnly,
    #[cfg(test)]
    AllowPrivateForTests,
}

pub(super) async fn fetch_source_url(raw_url: &str, limit: u64) -> Result<Vec<u8>, LarkError> {
    fetch_source_url_with_safety(raw_url, UrlSafety::PublicOnly, limit).await
}

async fn fetch_source_url_with_safety(
    raw_url: &str,
    safety: UrlSafety,
    limit: u64,
) -> Result<Vec<u8>, LarkError> {
    fetch_source(raw_url, safety, limit)
        .await
        .map_err(|error| match error {
            LarkError::IllegalParam(_) => error,
            source => LarkError::UploadSourceRequest {
                source: Box::new(source),
            },
        })
}

async fn fetch_source(raw_url: &str, safety: UrlSafety, limit: u64) -> Result<Vec<u8>, LarkError> {
    let limit = limit.min(MAX_SOURCE_BYTES);
    let deadline = tokio::time::Instant::now() + SOURCE_URL_TIMEOUT;
    let url = parse_source_url(raw_url)?;
    let client = aioduct::TokioClient::builder()
        .redirect_policy(aioduct::RedirectPolicy::none())
        .timeout(SOURCE_URL_TIMEOUT)
        .build()?;
    let force_addr = tokio::time::timeout_at(deadline, resolve_source_addr(&client, &url, safety))
        .await
        .map_err(|_| TransportError::timeout(TimeoutPhase::Connect))??;
    let mut request = client
        .request(Method::GET, url.as_str())
        .map_err(|_| LarkError::invalid_parameter("source_url"))?;
    if let Some(addr) = force_addr {
        request = request.force_addr(addr);
    }
    let resp = tokio::time::timeout_at(deadline, request.send())
        .await
        .map_err(|_| TransportError::timeout(TimeoutPhase::Total))??;

    if resp.status() != StatusCode::OK {
        // External servers do not issue Lark diagnostic identifiers.
        return Err(TransportError::status(resp.status().as_u16(), &http::HeaderMap::new()).into());
    }

    let metadata = ApiResp {
        status_code: resp.status().as_u16(),
        header: http::HeaderMap::new(),
        raw_body: Vec::new(),
    };
    if resp.content_length().is_some_and(|len| len > limit) {
        return Err(metadata.body_too_large());
    }
    tokio::time::timeout_at(deadline, read_source_bytes_limited(resp, &metadata, limit))
        .await
        .map_err(|_| TransportError::body_timeout(metadata.status_code, &metadata.header))?
}

#[cfg(test)]
async fn validate_source_url(raw_url: &str, safety: UrlSafety) -> Result<Url, LarkError> {
    let url = parse_source_url(raw_url)?;
    let client = aioduct::TokioClient::builder()
        .redirect_policy(aioduct::RedirectPolicy::none())
        .timeout(SOURCE_URL_TIMEOUT)
        .build()?;
    resolve_source_addr(&client, &url, safety).await?;
    Ok(url)
}

fn parse_source_url(raw_url: &str) -> Result<Url, LarkError> {
    let url = Url::parse(raw_url).map_err(|_| LarkError::invalid_parameter("source_url"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(LarkError::unsupported(
            "source_url",
            "source URLs cannot contain credentials",
        ));
    }
    match url.scheme() {
        "http" | "https" => {}
        _ => {
            return Err(LarkError::unsupported(
                "source_url",
                "unsupported source_url scheme",
            ));
        }
    }

    Ok(url)
}

async fn resolve_source_addr(
    client: &aioduct::TokioClient,
    url: &Url,
    safety: UrlSafety,
) -> Result<Option<SocketAddr>, LarkError> {
    match safety {
        UrlSafety::PublicOnly => {}
        #[cfg(test)]
        UrlSafety::AllowPrivateForTests => return Ok(None),
    }

    let host = url
        .host_str()
        .ok_or_else(|| LarkError::missing("source_url", "source_url host is required"))?;
    let port = url.port_or_known_default().ok_or_else(|| {
        LarkError::invalid("source_url", "source_url port could not be determined")
    })?;
    let addrs = client.resolve_all(host, port).await?;
    let mut chosen = None;
    for addr in addrs {
        reject_blocked_ip(addr.ip())?;
        chosen.get_or_insert(addr);
    }
    chosen.map(Some).ok_or_else(|| {
        crate::TransportError::Connection {
            reason: crate::ConnectionFailure::Dns,
            io: None,
        }
        .into()
    })
}

async fn read_source_bytes_limited(
    resp: aioduct::Response,
    metadata: &ApiResp,
    limit: u64,
) -> Result<Vec<u8>, LarkError> {
    let mut stream = resp.into_bytes_stream();
    let mut data = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| metadata.body_error(error))?;
        if data
            .len()
            .checked_add(chunk.len())
            .is_none_or(|size| size as u64 > limit)
        {
            return Err(metadata.body_too_large());
        }
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

fn reject_blocked_ip(ip: IpAddr) -> Result<(), LarkError> {
    if is_blocked_ip(ip) {
        return Err(LarkError::invalid(
            "source_url",
            "source_url resolves to blocked address",
        ));
    }
    Ok(())
}

fn is_blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            ip.is_unspecified()
                || ip.is_loopback()
                || ip.is_private()
                || ip.is_link_local()
                || ip.is_broadcast()
                || ip.is_documentation()
                || ip.is_multicast()
                || ip.octets()[0] == 100 && (ip.octets()[1] & 0b1100_0000) == 0b0100_0000
                || ip.octets()[0] == 192 && ip.octets()[1] == 0 && ip.octets()[2] == 0
                || ip.octets()[0] == 198 && matches!(ip.octets()[1], 18 | 19)
                || ip.octets()[0] >= 240
        }
        IpAddr::V6(ip) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return is_blocked_ip(IpAddr::V4(mapped));
            }
            ip.is_unspecified()
                || ip.is_loopback()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip.is_multicast()
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use super::*;

    #[tokio::test]
    async fn rejects_loopback_source_url() {
        let err = validate_source_url("http://127.0.0.1/file.bin", UrlSafety::PublicOnly)
            .await
            .unwrap_err();
        assert!(
            matches!(err,LarkError::IllegalParam(field) if field.field=="source_url" && field.kind==crate::ParameterKind::Invalid)
        );
    }

    #[tokio::test]
    async fn rejects_private_dns_source_url() {
        let err = validate_source_url("http://localhost/file.bin", UrlSafety::PublicOnly)
            .await
            .unwrap_err();
        assert!(
            matches!(err,LarkError::IllegalParam(field) if field.field=="source_url" && field.kind==crate::ParameterKind::Invalid)
        );
    }

    #[tokio::test]
    async fn rejects_ipv4_mapped_loopback_source_url() {
        let err = validate_source_url("http://[::ffff:127.0.0.1]/file.bin", UrlSafety::PublicOnly)
            .await
            .unwrap_err();
        assert!(
            matches!(err,LarkError::IllegalParam(field) if field.field=="source_url" && field.kind==crate::ParameterKind::Invalid)
        );
    }

    #[tokio::test]
    async fn fetches_source_url_when_private_allowed_for_tests() {
        let (addr, _handle) =
            source_server("HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello")
                .await;

        let bytes = fetch_source_url_with_safety(
            &format!("http://{addr}/voice.opus"),
            UrlSafety::AllowPrivateForTests,
            5,
        )
        .await
        .unwrap();

        assert_eq!(bytes, b"hello");
    }

    #[tokio::test]
    async fn rejects_oversized_source_url_by_content_length() {
        let (addr, _handle) = source_server(
            "HTTP/1.1 200 OK\r\nContent-Length: 67108865\r\nConnection: close\r\n\r\n",
        )
        .await;

        let err = fetch_source_url_with_safety(
            &format!("http://{addr}/huge.bin"),
            UrlSafety::AllowPrivateForTests,
            5,
        )
        .await
        .unwrap_err();

        assert!(matches!(
            err.transport(),
            Some(crate::TransportError::Body {
                reason: crate::BodyFailure::TooLarge,
                status: Some(200),
                ..
            })
        ));
    }

    #[tokio::test]
    async fn rejects_non_ok_source_url_status() {
        let (addr, _handle) =
            source_server("HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").await;

        let err = fetch_source_url_with_safety(
            &format!("http://{addr}/empty.bin"),
            UrlSafety::AllowPrivateForTests,
            5,
        )
        .await
        .unwrap_err();

        assert_eq!(err.status(), Some(204));
    }

    #[tokio::test]
    async fn chunked_sources_stop_when_the_application_limit_is_exceeded() {
        let (addr, _handle) = source_server(concat!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
            "3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n"
        ))
        .await;
        let error = fetch_source_url_with_safety(
            &format!("http://{addr}/file?signature=private"),
            UrlSafety::AllowPrivateForTests,
            5,
        )
        .await
        .unwrap_err();
        assert!(matches!(
            error.transport(),
            Some(TransportError::Body {
                reason: crate::BodyFailure::TooLarge,
                ..
            })
        ));
        assert!(!format!("{error:?} {error}").contains("private"));
    }

    #[tokio::test]
    async fn a_source_does_not_follow_redirects_or_send_credentials() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = vec![0u8; 4096];
            let size = stream.read(&mut request).await.unwrap();
            let headers = std::str::from_utf8(&request[..size])
                .unwrap()
                .to_lowercase();
            assert!(headers.starts_with("get /original "));
            assert!(!headers.contains("authorization:") && !headers.contains("dpop:"));
            let response = concat!(
                "HTTP/1.1 307 Temporary Redirect\r\nLocation: /other\r\n",
                "X-Tt-Logid: private-id\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(response.as_bytes()).await.unwrap();
        });
        let error = fetch_source_url_with_safety(
            &format!("http://{addr}/original"),
            UrlSafety::AllowPrivateForTests,
            5,
        )
        .await
        .unwrap_err();
        server.await.unwrap();
        assert!(matches!(error, LarkError::UploadSourceRequest { .. }));
        assert_eq!(
            error.submission_state(),
            crate::SubmissionState::NotSubmitted
        );
        assert_eq!(error.clone(), error);
        assert_ne!(error, *error.cause());
        assert_eq!(error.status(), Some(307));
        assert!(error.log_id().is_none());
        assert!(!format!("{error:?} {error}").contains("private"));
    }

    #[test]
    fn url_credentials_and_non_http_schemes_are_rejected() {
        for raw in ["https://name:private@host/file", "file:///private/secret"] {
            let error = parse_source_url(raw).unwrap_err();
            assert!(matches!(&error,LarkError::IllegalParam(field) if field.field=="source_url"));
            assert!(!format!("{error:?} {error}").contains("private"));
        }
    }

    async fn source_server(
        response: &'static str,
    ) -> (std::net::SocketAddr, tokio::task::JoinHandle<()>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = tokio::spawn(async move {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf).await;
            let _ = stream.write_all(response.as_bytes()).await;
            let _ = stream.shutdown().await;
        });
        (addr, handle)
    }
}
