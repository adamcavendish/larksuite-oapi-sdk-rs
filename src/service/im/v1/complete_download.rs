//! Sequential downloads of immutable IM attachments.

use std::time::Duration;

use bytes::Bytes;
use http::header::{
    ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_RANGE, CONTENT_TYPE, ETAG, HeaderMap, HeaderValue,
    IF_RANGE, RANGE,
};
use serde::de::IgnoredAny;

use self::MessageResourceDownloadFailure as Failure;
use super::{GetMessageResourceDownloadQuery, MessageResourceDownload, MessageResourceKey};
use crate::config::Config;
use crate::error::LarkError;
use crate::req::RequestOption;
use crate::resp::ApiResp;
use crate::service::common::{DownloadStreamResp, validate_user_or_tenant};
use crate::transport::SensitiveResource;

const PART_SIZE: u64 = 32 * 1024 * 1024;
const ERROR_LIMIT: usize = 64 * 1024;
const RESOURCE: SensitiveResource =
    SensitiveResource::ImRead("/open-apis/im/v1/messages/:message_id/resources/:file_key");

/// Why a complete message resource stream could not deliver the original attachment.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum MessageResourceDownloadFailure {
    /// The response was neither a requested range nor an acceptable full response.
    #[error("unexpected HTTP status")]
    UnexpectedStatus,
    /// Only identity encoding preserves the byte offsets used for continuation.
    #[error("unsupported content encoding")]
    UnsupportedEncoding,
    /// The server did not describe a contiguous, bounded range with a known total.
    #[error("invalid content range")]
    InvalidRange,
    /// The attachment size or a previously observed strong ETag changed or disappeared.
    #[error("attachment changed")]
    RepresentationChanged,
    /// The body size contradicts the declared framing.
    #[error("inconsistent byte count")]
    LengthMismatch,
    /// The response ended prematurely and recovery was unavailable or exhausted.
    #[error("interrupted response")]
    Interrupted,
    /// Too many responses were needed for the advertised size.
    #[error("too many partial responses")]
    ResponseLimit,
    /// The declared or accumulated length exceeded the collection limit.
    #[error("attachment exceeds the {max_bytes}-byte limit")]
    ByteLimit {
        /// Maximum complete attachment size selected by the caller.
        max_bytes: usize,
    },
    /// The process could not allocate space for another chunk.
    #[error("could not allocate the attachment buffer")]
    AllocationFailed,
}

fn failure(response: &ApiResp, reason: Failure) -> LarkError {
    LarkError::MessageResourceDownload {
        reason,
        status: response.status_code,
        log_id: response.diagnostic_id().map(str::to_owned),
    }
}

fn decimal(value: &str) -> Option<u64> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn content_range(headers: &HeaderMap) -> Option<(u64, u64, u64)> {
    let mut values = headers.get_all(CONTENT_RANGE).iter();
    let (unit, range) = values.next()?.to_str().ok()?.trim().split_once(' ')?;
    if values.next().is_some() || !unit.eq_ignore_ascii_case("bytes") {
        return None;
    }
    let (range, total) = range.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    let (start, end, total) = (decimal(start)?, decimal(end)?, decimal(total)?);
    (start <= end && end < total).then_some((start, end, total))
}

fn strong_etag(headers: &HeaderMap) -> Option<&HeaderValue> {
    let mut values = headers.get_all(ETAG).iter();
    let value = values.next()?;
    let [b'"', tag @ .., b'"'] = value.as_bytes() else {
        return None;
    };
    (values.next().is_none() && tag.iter().all(|&b| b > 0x20 && b != b'"' && b != 0x7f))
        .then_some(value)
}

struct Part {
    response: DownloadStreamResp,
    // A full response to a continuation starts at zero. Discard its prefix
    // as chunks arrive, without buffering bytes already handed to the caller.
    position: u64,
    end_exclusive: Option<u64>,
}

/// Recovery settings for a single complete IM attachment download.
#[derive(Debug, Clone, Copy, Default)]
#[must_use]
pub struct CompleteDownloadOptions {
    max_resume_attempts: Option<u32>,
}

impl CompleteDownloadOptions {
    /// Limit extra range requests after interrupted HTTP 206 bodies across this download.
    /// Zero disables recovery. Normal range continuations do not consume this budget.
    ///
    /// By default, each part can resume up to the client's `max_attempts` minus one.
    /// An explicit limit replaces that setting for body recovery only. The SDK still
    /// allows at most three consecutive resumes and three seconds of total backoff.
    pub fn max_resume_attempts(mut self, attempts: u32) -> Self {
        self.max_resume_attempts = Some(attempts);
        self
    }
}

/// A complete message attachment read through verified EOF. The name and
/// media type are untrusted hints. An application should choose a safe output
/// path independently.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DownloadedAttachment {
    /// First accepted response's file name, when supplied.
    pub file_name: Option<String>,
    /// First accepted response's unique, nonempty Content-Type, if available.
    pub content_type: Option<String>,
    /// Declared length of the entire attachment, when known.
    pub content_length: Option<u64>,
    /// Bytes received in order across all accepted responses.
    pub data: Vec<u8>,
}

redacted_debug!(DownloadedAttachment);

/// A pull-based, validated IM attachment download. Read to successful EOF
/// before publishing the file. Drop the stream to cancel outstanding work.
pub struct CompleteMessageResourceStream<'a> {
    config: &'a Config,
    query: GetMessageResourceDownloadQuery<'a>,
    option: RequestOption,
    file_name: Option<String>,
    content_type: Option<HeaderValue>,
    total: Option<u64>,
    validator: Option<HeaderValue>,
    delivered: u64,
    part: Option<Part>,
    responses_left: u64,
    resumes_left: Option<u32>,
    consecutive_resumes: u32,
    wait_left: Duration,
    finished: bool,
}

impl<'a> MessageResourceDownload<'a> {
    /// Download a complete message attachment with a user or tenant token.
    ///
    /// Requires message read access (e.g. `im:message:readonly`). Files use
    /// sequential 32 MiB ranges. Images use one full response. Read through
    /// [`CompleteMessageResourceStream::next_chunk`] until it returns `Ok(None)`.
    /// A ranged body interrupted in transit can resume at the delivered offset.
    /// Use [`Self::get_complete_stream_with_options`] to set a download-wide resume limit.
    /// The SDK owns Range, If-Range and Accept-Encoding and rejects redirects.
    /// Use [`Self::get_stream_by_query`] for raw response headers or custom ranges.
    pub async fn get_complete_stream_by_query(
        &self,
        query: &GetMessageResourceDownloadQuery<'a>,
        option: &RequestOption,
    ) -> Result<CompleteMessageResourceStream<'a>, LarkError> {
        self.get_complete_stream_with_options(query, option, &CompleteDownloadOptions::default())
            .await
    }

    /// Open a complete attachment with a user or tenant token and per-download recovery settings.
    ///
    /// The access requirements and range checks are the same as for
    /// [`Self::get_complete_stream_by_query`]. Each HTTP request keeps the client's
    /// retry policy, including credential refresh.
    pub async fn get_complete_stream_with_options(
        &self,
        query: &GetMessageResourceDownloadQuery<'a>,
        option: &RequestOption,
        options: &CompleteDownloadOptions,
    ) -> Result<CompleteMessageResourceStream<'a>, LarkError> {
        validate_user_or_tenant(self.config, option)?;
        let ranged = matches!(query.key, MessageResourceKey::File(_));
        for headers in [Some(self.config.default_headers()), option.headers.as_ref()]
            .into_iter()
            .flatten()
        {
            if headers.contains_key(RANGE)
                || headers.contains_key(IF_RANGE)
                || headers.contains_key(ACCEPT_ENCODING)
                || headers.contains_key("dpop")
            {
                return Err(LarkError::conflict(
                    "headers",
                    "complete downloads manage Range, If-Range, Accept-Encoding and DPoP",
                ));
            }
        }

        let mut stream = CompleteMessageResourceStream {
            config: self.config,
            query: *query,
            option: option.clone(),
            file_name: None,
            content_type: None,
            total: None,
            validator: None,
            delivered: 0,
            part: None,
            responses_left: 0,
            resumes_left: options.max_resume_attempts,
            consecutive_resumes: 0,
            wait_left: Duration::from_secs(3),
            finished: false,
        };
        let mut first = stream.fetch(ranged).await?;
        if ranged && matches!(first.api_resp.status_code, 400 | 416) {
            drop(first);
            first = stream.fetch(false).await?;
            stream.accept(first, false)?;
        } else {
            stream.accept(first, ranged)?;
        }
        Ok(stream)
    }
}

impl CompleteMessageResourceStream<'_> {
    /// The filename suggested by the first usable response. Treat it as untrusted.
    pub fn file_name(&self) -> Option<&str> {
        self.file_name.as_deref()
    }

    /// The first accepted response's untrusted Content-Type, including parameters.
    /// Missing, empty, repeated or non-text values yield `None`. No body bytes are read.
    pub fn content_type(&self) -> Option<&str> {
        self.content_type.as_ref()?.to_str().ok()
    }

    /// Size in bytes of the entire attachment, if known.
    pub fn content_length(&self) -> Option<u64> {
        self.total
    }

    /// Buffer a fresh stream within a byte limit, returning bytes only at
    /// verified EOF. A known total exceeding the limit fails before the first
    /// body read. An unknown length is checked as each chunk arrives.
    ///
    /// Call this before `next_chunk`. A stream already consumed, partially
    /// read or terminated by an error cannot provide a complete buffer.
    pub async fn collect_limited(
        mut self,
        max_bytes: usize,
    ) -> Result<DownloadedAttachment, LarkError> {
        let first = self
            .part
            .as_ref()
            .filter(|_| self.delivered == 0 && !self.finished)
            .ok_or_else(|| {
                LarkError::invalid("stream", "collection requires an unread attachment")
            })?;
        let status = first.response.api_resp.status_code;
        let log_id = first.response.api_resp.diagnostic_id().map(str::to_owned);
        let failure = |reason| LarkError::MessageResourceDownload {
            reason,
            status,
            log_id: log_id.clone(),
        };
        if self
            .content_length()
            .is_some_and(|size| size > max_bytes as u64)
        {
            return Err(failure(Failure::ByteLimit { max_bytes }));
        }
        let mut data = Vec::new();
        while let Some(chunk) = self.next_chunk().await? {
            if data
                .len()
                .checked_add(chunk.len())
                .is_none_or(|size| size > max_bytes)
            {
                return Err(failure(Failure::ByteLimit { max_bytes }));
            }
            data.try_reserve(chunk.len())
                .map_err(|_| failure(Failure::AllocationFailed))?;
            data.extend_from_slice(&chunk);
        }
        Ok(DownloadedAttachment {
            file_name: self.file_name.take(),
            content_type: self.content_type().map(str::to_owned),
            content_length: self.content_length(),
            data,
        })
    }

    fn range_end(&self) -> u64 {
        self.delivered
            .saturating_add(PART_SIZE - 1)
            .min(self.total.unwrap_or(u64::MAX).saturating_sub(1))
    }

    async fn fetch(&mut self, ranged: bool) -> Result<DownloadStreamResp, LarkError> {
        let end = self.range_end();
        let headers = self.option.headers.get_or_insert_with(HeaderMap::new);
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        if ranged {
            let range = format!("bytes={}-{end}", self.delivered);
            headers.insert(
                RANGE,
                HeaderValue::from_str(&range)
                    .map_err(|_| LarkError::invalid("range", "invalid byte range"))?,
            );
            if let Some(etag) = &self.validator {
                headers.insert(IF_RANGE, etag.clone());
            }
        } else {
            headers.remove(RANGE);
        }
        // A fresh request retains normal credential refresh and signing. Only
        // this layer can recover after bytes have reached the caller.
        MessageResourceDownload {
            config: self.config,
        }
        .request(&self.query, &self.option)
        .retry_same_request()
        .download_stream_with_error_limit(Some(ERROR_LIMIT))
        .await
    }

    fn accept(&mut self, mut response: DownloadStreamResp, ranged: bool) -> Result<(), LarkError> {
        let meta = &response.api_resp;
        let invalid = |reason| failure(meta, reason);
        let (position, end_exclusive, total) = match meta.status_code {
            206 if ranged => {
                let (start, end, total) =
                    content_range(&meta.header).ok_or_else(|| invalid(Failure::InvalidRange))?;
                if start != self.delivered || end > self.range_end() {
                    return Err(invalid(Failure::InvalidRange));
                }
                (start, Some(end + 1), Some(total))
            }
            200 if !meta.header.contains_key(CONTENT_RANGE) => {
                let total = response.content_length.or(self.total);
                (0, total, total)
            }
            _ => {
                if let Err(err @ LarkError::Api(_)) =
                    meta.decode_json_for::<IgnoredAny>(Some(RESOURCE))
                {
                    return Err(err);
                }
                return Err(invalid(Failure::UnexpectedStatus));
            }
        };
        if meta
            .header
            .get_all(CONTENT_ENCODING)
            .iter()
            .any(|v| !v.as_bytes().eq_ignore_ascii_case(b"identity"))
        {
            return Err(invalid(Failure::UnsupportedEncoding));
        }
        if self.total.is_some() && self.total != total {
            return Err(invalid(Failure::RepresentationChanged));
        }
        if let (Some(length), Some(end)) = (response.content_length, end_exclusive)
            && length != end - position
        {
            return Err(invalid(Failure::LengthMismatch));
        }
        let etag = strong_etag(&meta.header);
        if self.validator.is_some() && self.validator.as_ref() != etag {
            return Err(invalid(Failure::RepresentationChanged));
        }
        if self.validator.is_none() {
            self.validator = etag.cloned();
        }
        if self.total.is_none() {
            self.file_name = response.file_name.take();
            let mut types = meta.header.get_all(CONTENT_TYPE).iter();
            self.content_type = types
                .next()
                .filter(|value| !value.is_empty() && types.next().is_none())
                .cloned();
            self.total = total;
            // Bound amplification even if the server returns one byte at a time.
            self.responses_left = total
                .unwrap_or(0)
                .div_ceil(PART_SIZE)
                .saturating_mul(4)
                .max(64);
        }
        self.responses_left -= 1;
        self.part = Some(Part {
            response,
            position,
            end_exclusive,
        });
        Ok(())
    }

    /// Return the next bytes in order, or `None` at verified EOF. Errors
    /// terminate the stream. Discard any partial output on failure.
    pub async fn next_chunk(&mut self) -> Result<Option<Bytes>, LarkError> {
        if self.finished {
            return Ok(None);
        }
        let result = self.read_chunk().await;
        if !matches!(result, Ok(Some(_))) {
            self.finished = true;
            self.part = None;
        }
        result
    }

    async fn read_chunk(&mut self) -> Result<Option<Bytes>, LarkError> {
        loop {
            let Some(part) = &mut self.part else {
                let response = self.fetch(true).await?;
                self.accept(response, true)?;
                continue;
            };
            let read = part.response.body.next_chunk().await;
            let meta = &part.response.api_resp;
            let retry_delay = match read {
                Ok(Some(chunk)) if !chunk.is_empty() => {
                    let start = part.position;
                    part.position = start
                        .checked_add(chunk.len() as u64)
                        .filter(|&end| part.end_exclusive.is_none_or(|limit| end <= limit))
                        .ok_or_else(|| failure(meta, Failure::LengthMismatch))?;
                    if part.position <= self.delivered {
                        continue;
                    }
                    let skip = (self.delivered - start) as usize;
                    self.delivered = part.position;
                    return Ok(Some(chunk.slice(skip..)));
                }
                Ok(None) if part.end_exclusive.is_none_or(|end| end == part.position) => {
                    if self.total.is_none_or(|total| total == self.delivered) {
                        return Ok(None);
                    }
                    self.consecutive_resumes = 0;
                    None
                }
                Err(LarkError::Transport(crate::TransportError::Body {
                    reason: crate::BodyFailure::Protocol | crate::BodyFailure::Cancelled,
                    ..
                })) => {
                    return Err(failure(meta, Failure::Interrupted));
                }
                _ => {
                    let exhausted = match self.resumes_left {
                        Some(left) => left == 0,
                        None => self.consecutive_resumes + 1 >= self.config.max_attempts(),
                    };
                    if meta.status_code != 206
                        || self.total == Some(self.delivered)
                        || self.consecutive_resumes >= 3
                        || exhausted
                    {
                        return Err(failure(meta, Failure::Interrupted));
                    }
                    let delay = Duration::from_millis(300 << self.consecutive_resumes);
                    self.wait_left = self
                        .wait_left
                        .checked_sub(delay)
                        .ok_or_else(|| failure(meta, Failure::Interrupted))?;
                    self.consecutive_resumes += 1;
                    if let Some(left) = &mut self.resumes_left {
                        *left -= 1;
                    }
                    Some(delay)
                }
            };
            if self.responses_left == 0 {
                return Err(failure(meta, Failure::ResponseLimit));
            }
            self.part = None;
            if let Some(delay) = retry_delay {
                tokio::time::sleep(delay).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Failure, LarkError};

    #[test]
    fn download_errors_preserve_distinct_reasons() {
        let reasons = [
            Failure::UnexpectedStatus,
            Failure::UnsupportedEncoding,
            Failure::InvalidRange,
            Failure::RepresentationChanged,
            Failure::LengthMismatch,
            Failure::Interrupted,
            Failure::ResponseLimit,
            Failure::ByteLimit { max_bytes: 1 },
            Failure::ByteLimit { max_bytes: 2 },
            Failure::AllocationFailed,
        ];
        for (index, reason) in reasons.iter().enumerate() {
            let error = LarkError::MessageResourceDownload {
                reason: reason.clone(),
                status: 206,
                log_id: None,
            };
            assert_eq!(error.message_resource_download_failure(), Some(reason));
            assert!(!reasons[..index].contains(reason));
        }
        assert!(
            LarkError::RepeatedPageToken
                .message_resource_download_failure()
                .is_none()
        );
    }
}
