//! Mail attachment links and explicit, bounded downloads.

use serde::{Deserialize, Serialize};

use self::MailAttachmentDownloadFailure::{Incomplete, Request, Status, Timeout, TooLarge};
use super::messages::validate_mailbox;
use super::{
    AttachmentDownloadFailedReason, DownloadUrlUserMailboxMessageAttachmentResp,
    DownloadUrlUserMailboxMessageAttachmentRespData, ResponseAttachmentDownloadUrlItem,
    UserMailboxMessageAttachmentResource,
};
use crate::config::Config;
use crate::constants::AccessTokenType;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::service::common::{RestRequest, validate_path_id};

/// Links and individual failures returned for a personal mail template.
#[derive(Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DownloadUrlUserMailboxTemplateAttachmentRespData {
    /// Sensitive links. Match by attachment ID, independent of response order.
    #[serde(default)]
    pub download_urls: Vec<ResponseAttachmentDownloadUrlItem>,
    /// Reasons returned for the attachments that could not be linked.
    #[serde(default)]
    pub failed_reasons: Vec<AttachmentDownloadFailedReason>,
}

redacted_debug!(DownloadUrlUserMailboxTemplateAttachmentRespData);
impl_resp_v2!(
    DownloadUrlUserMailboxTemplateAttachmentResp,
    DownloadUrlUserMailboxTemplateAttachmentRespData,
    redacted
);

/// Attachment operations for personal mail templates.
pub struct UserMailboxTemplateAttachmentResource<'a> {
    pub(super) config: &'a Config,
}

fn validate_attachment_ids(ids: &[&str]) -> Result<(), LarkError> {
    if ids.is_empty() || ids.iter().any(|id| id.trim().is_empty()) {
        return Err(LarkError::invalid(
            "attachment_ids",
            "attachment_ids must contain one or more nonblank IDs",
        ));
    }
    Ok(())
}

impl UserMailboxMessageAttachmentResource<'_> {
    /// Request links with a user or tenant token and `mail:user_mailbox.message.body:read`.
    /// Only users can select `me`. Normal GET retries apply. Check `failed_ids` and
    /// `failed_reasons` even on success. Links last two hours and allow two uses.
    /// Only an explicit [download](Self::download) fetches bytes.
    pub async fn download_url(
        &self,
        user_mailbox_id: &str,
        message_id: &str,
        attachment_ids: &[&str],
        option: &RequestOption,
    ) -> Result<DownloadUrlUserMailboxMessageAttachmentResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("message_id", message_id)?;
        validate_attachment_ids(attachment_ids)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/messages/:message_id/attachments/download_url",
            vec![AccessTokenType::Tenant, AccessTokenType::User],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("message_id", message_id)
        .query_values("attachment_ids", Some(attachment_ids.iter().copied()))
        .send_v2_response::<DownloadUrlUserMailboxMessageAttachmentRespData, DownloadUrlUserMailboxMessageAttachmentResp>()
        .await
    }

    /// Fetch a trusted HTTPS link from [Self::download_url] once, without
    /// platform credentials, gateway rewrites, retries or redirects. Buffer up
    /// to `max_bytes` inclusive. Zero allows only an empty file.
    pub async fn download(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, LarkError> {
        download_attachment(self.config, url, max_bytes).await
    }
}

impl UserMailboxTemplateAttachmentResource<'_> {
    /// Request links with a user or tenant token and `mail:user_mailbox.message:readonly`.
    /// Only users can select `me`. Normal GET retries apply. Check `failed_reasons`
    /// even on success. Only an explicit [download](Self::download) fetches bytes.
    pub async fn download_url(
        &self,
        user_mailbox_id: &str,
        template_id: &str,
        attachment_ids: &[&str],
        option: &RequestOption,
    ) -> Result<DownloadUrlUserMailboxTemplateAttachmentResp, LarkError> {
        validate_mailbox(self.config, user_mailbox_id, option)?;
        validate_path_id("template_id", template_id)?;
        validate_attachment_ids(attachment_ids)?;
        RestRequest::new(
            self.config,
            http::Method::GET,
            "/open-apis/mail/v1/user_mailboxes/:user_mailbox_id/templates/:template_id/attachments/download_url",
            vec![AccessTokenType::User, AccessTokenType::Tenant],
            option,
        )
        .path_param("user_mailbox_id", user_mailbox_id)
        .path_param("template_id", template_id)
        .query_values("attachment_ids", Some(attachment_ids.iter().copied()))
        .send_v2_response::<DownloadUrlUserMailboxTemplateAttachmentRespData, DownloadUrlUserMailboxTemplateAttachmentResp>()
        .await
    }

    /// Fetch a trusted HTTPS template link once with the same inclusive byte
    /// limit and credential isolation as [UserMailboxMessageAttachmentResource::download].
    pub async fn download(&self, url: &str, max_bytes: usize) -> Result<Vec<u8>, LarkError> {
        download_attachment(self.config, url, max_bytes).await
    }
}

/// Failure of a signed attachment GET, without the link, headers or body.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MailAttachmentDownloadFailure {
    /// The external request failed before receiving a response.
    #[error("request failed")]
    Request,
    /// The configured timeout elapsed during the request or body transfer.
    #[error("download timed out")]
    Timeout,
    /// The server did not return HTTP 200 for a complete file.
    #[error("unexpected HTTP status {0}")]
    Status(u16),
    /// The declared or received file size exceeded the caller's byte limit.
    #[error("attachment exceeds {max_bytes} bytes")]
    TooLarge {
        /// Inclusive limit supplied by the caller.
        max_bytes: usize,
    },
    /// Reading the body failed or the length did not match the response.
    #[error("incomplete response body")]
    Incomplete,
}

async fn download_attachment(
    config: &Config,
    url: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, LarkError> {
    // Validate the original authority as well: URL parsing can repair a missing host.
    let invalid = || LarkError::invalid("url", "expected a signed HTTPS attachment URL");
    let parsed = url::Url::parse(url).map_err(|_| invalid())?;
    let uri = url.parse::<http::Uri>().map_err(|_| invalid())?;
    if uri.scheme() != Some(&http::uri::Scheme::HTTPS)
        || uri
            .authority()
            .is_none_or(|a| a.host().is_empty() || a.as_str().contains('@'))
        || !parsed.has_host()
        || parsed.fragment().is_some()
        || url.contains('\\')
    {
        return Err(invalid());
    }
    // Pass the untouched path and query to the external transport.
    fetch_attachment(config, url, max_bytes).await
}

async fn fetch_attachment(
    config: &Config,
    url: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, LarkError> {
    let response = config
        .non_replaying_http_client
        .request(http::Method::GET, url)
        .map_err(|_| Request)?
        .read_timeout(config.req_timeout)
        .send()
        .await
        .map_err(|error| if error.is_timeout() { Timeout } else { Request })?;
    if response.status() != http::StatusCode::OK {
        return Err(Status(response.status().as_u16()).into());
    }
    let length = response.content_length();
    if length.is_some_and(|n| n > max_bytes as u64) {
        return Err(TooLarge { max_bytes }.into());
    }
    let mut stream = response.into_bytes_stream();
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| {
            if error.is_timeout() {
                Timeout
            } else {
                Incomplete
            }
        })?;
        if chunk.len() > max_bytes - bytes.len() {
            return Err(TooLarge { max_bytes }.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    if length.is_some_and(|n| n != bytes.len() as u64) {
        return Err(Incomplete.into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::TcpListener;
    use tokio::time::timeout;

    use super::*;
    use crate::LarkClient;

    // Exercise the external transport on loopback below the public HTTPS check.
    // Keep the connection open for responses that must fail before EOF.
    async fn fetch(reply: &[u8], limit: usize, close: bool) -> Result<Vec<u8>, LarkError> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let target = "/file%2Fpart?z=private-value%2By&x=1&x=2+3";
        let mut headers = http::HeaderMap::new();
        headers.insert("authorization", "Bearer private-token".parse().unwrap());
        headers.insert("dpop", "private-proof".parse().unwrap());
        headers.insert("x-custom", "private-header".parse().unwrap());
        let client = LarkClient::builder("app", "secret")
            .default_headers(headers)
            .platform_url_resolver(Arc::new(|_: &str| panic!("unexpected platform request")))
            .max_attempts(3)
            .timeout(Duration::from_secs(1))
            .build()
            .unwrap();
        let server = async {
            let (stream, _) = listener.accept().await.unwrap();
            let mut stream = BufReader::new(stream);
            let mut request = String::new();
            while !request.ends_with("\r\n\r\n") {
                assert_ne!(stream.read_line(&mut request).await.unwrap(), 0);
            }
            assert_eq!(
                request.lines().next().unwrap(),
                format!("GET {target} HTTP/1.1")
            );
            let headers = request.split_once("\r\n").unwrap().1.to_ascii_lowercase();
            for name in ["authorization:", "dpop:", "x-custom:", "private-"] {
                assert!(!headers.contains(name));
            }
            stream.get_mut().write_all(reply).await.unwrap();
            if close {
                stream.get_mut().shutdown().await.unwrap();
            }
            stream
        };
        let url = format!("http://{addr}{target}");
        let (result, _stream) = timeout(Duration::from_secs(5), async {
            tokio::join!(fetch_attachment(client.config(), &url, limit), server)
        })
        .await
        .unwrap();
        if let Err(err) = &result {
            assert!(!format!("{err:?} {err}").contains("private-"));
        }
        result
    }

    #[tokio::test]
    async fn external_get_preserves_signature_binary_and_inclusive_limit() {
        let reply = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\n\x00\xff\r\n1\r\na\r\n0\r\n\r\n";
        assert_eq!(fetch(reply, 3, false).await.unwrap(), b"\x00\xffa");
        let empty = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
        assert!(fetch(empty, 0, false).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn oversized_and_unsuccessful_responses_stop_before_eof() {
        let failure = TooLarge { max_bytes: 3 };
        assert_eq!(failure.clone(), failure);
        assert_ne!(failure, TooLarge { max_bytes: 4 });
        for reply in [
            &b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n"[..],
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n2\r\ncd\r\n",
        ] {
            let err = fetch(reply, 3, false).await.unwrap_err();
            assert_eq!(err.mail_attachment_download_failure(), Some(&failure));
        }
        for status in [206, 302, 403, 504] {
            let reply = format!(
                "HTTP/1.1 {status} Error\r\nLocation: /private-redirect\r\nContent-Length: 100\r\n\r\nprivate-echo"
            );
            let err = fetch(reply.as_bytes(), 3, false).await.unwrap_err();
            assert_eq!(
                err.mail_attachment_download_failure(),
                Some(&Status(status))
            );
        }
    }

    #[tokio::test]
    async fn truncated_or_stalled_bodies_never_return_partial_bytes() {
        let reply = b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nprivate-";
        for (close, reason) in [(true, Incomplete), (false, Timeout)] {
            let err = fetch(reply, 10, close).await.unwrap_err();
            assert_eq!(err.mail_attachment_download_failure(), Some(&reason));
        }
    }
}
