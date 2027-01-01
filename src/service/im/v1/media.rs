//! Explicitly upload a message attachment before sending it.

#[cfg(feature = "messaging")]
mod duration;
#[cfg(feature = "messaging")]
mod safety;
#[cfg(feature = "messaging")]
mod source;

use super::{Attachment, FileResource, ImageResource, V1};
use crate::LarkError;
use crate::req::RequestOption;

const IMAGE_LIMIT: u64 = 10 * 1024 * 1024;
const FILE_LIMIT: u64 = 30 * 1024 * 1024;

/// One owned source of bytes. The SDK reads the source only when
/// [V1::upload] is called. Files and URLs require the messaging feature.
///
/// Each upload has exactly one source.
///
/// ```
/// use larksuite_oapi_sdk_rs::service::im::{MediaUpload, UploadSource};
/// let source = UploadSource::Bytes(vec![1, 2, 3]);
/// let _upload = MediaUpload::image(source);
/// ```
///
/// ```compile_fail,E0061
/// use larksuite_oapi_sdk_rs::service::im::{MediaUpload, UploadSource};
/// let source = UploadSource::Bytes(vec![1, 2, 3]);
/// let _upload = MediaUpload::image(source, UploadSource::Bytes(vec![4]));
/// ```
#[non_exhaustive]
pub enum UploadSource {
    /// Move an existing allocation into the upload.
    Bytes(Vec<u8>),
    /// Read an authorized local path on a blocking worker. The application
    /// chooses which paths it trusts, including any symbolic link targets.
    #[cfg(feature = "messaging")]
    Path(std::path::PathBuf),
    /// Consume a previously authorized regular file and read from the start.
    #[cfg(feature = "messaging")]
    File(std::fs::File),
    /// Fetch an external public HTTP(S) URL without redirects or Lark credentials.
    #[cfg(feature = "messaging")]
    Url(String),
}

redacted_debug!(UploadSource);

impl UploadSource {
    async fn read(self, limit: u64) -> Result<Vec<u8>, LarkError> {
        let data = match self {
            Self::Bytes(bytes) => bytes,
            #[cfg(feature = "messaging")]
            Self::Path(path) => source::read_path(path, limit).await?,
            #[cfg(feature = "messaging")]
            Self::File(file) => source::read_handle(file, limit).await?,
            #[cfg(feature = "messaging")]
            Self::Url(url) => safety::fetch_source_url(&url, limit).await?,
        };
        check_size(data.len() as u64, limit)?;
        Ok(data)
    }
}

/// Document formats supported by the IM file endpoint. Select audio or video
/// separately when the upload should carry a duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum UploadFileType {
    /// Other binary files.
    Stream,
    /// PDF document.
    Pdf,
    /// Word document.
    Doc,
    /// Excel workbook.
    Xls,
    /// PowerPoint presentation.
    Ppt,
}

impl UploadFileType {
    fn as_str(self) -> &'static str {
        match self {
            Self::Stream => "stream",
            Self::Pdf => "pdf",
            Self::Doc => "doc",
            Self::Xls => "xls",
            Self::Ppt => "ppt",
        }
    }
}

/// How to populate the optional duration of an Opus clip or MP4 video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MediaDuration {
    /// Omit the field. The platform may omit the displayed playback time.
    Omit,
    /// Use a strictly positive number of milliseconds.
    Milliseconds(i64),
    /// Read timing metadata from Ogg Opus or MP4 bytes.
    #[cfg(feature = "messaging")]
    Infer,
}

enum Kind {
    Image,
    File {
        file_name: String,
        format: FileFormat,
    },
}

#[derive(Clone, Copy)]
enum FileFormat {
    Regular(UploadFileType),
    Audio(MediaDuration),
    Video(MediaDuration),
}

impl FileFormat {
    fn file_type(self) -> &'static str {
        match self {
            Self::Regular(kind) => kind.as_str(),
            Self::Audio(_) => "opus",
            Self::Video(_) => "mp4",
        }
    }

    fn duration_ms(self, _data: &[u8]) -> Result<Option<i64>, LarkError> {
        match self {
            Self::Regular(_)
            | Self::Audio(MediaDuration::Omit)
            | Self::Video(MediaDuration::Omit) => Ok(None),
            Self::Audio(MediaDuration::Milliseconds(value))
            | Self::Video(MediaDuration::Milliseconds(value)) => Ok(Some(value)),
            #[cfg(feature = "messaging")]
            Self::Audio(MediaDuration::Infer) => duration::infer_audio_duration_ms(_data).map(Some),
            #[cfg(feature = "messaging")]
            Self::Video(MediaDuration::Infer) => duration::infer_video_duration_ms(_data).map(Some),
        }
    }
}

/// A single upload, independent of the message that may eventually use it.
/// The SDK accepts up to 10 MiB for images and 30 MiB for all other files.
/// Use [Self::max_bytes] for a lower application limit.
#[must_use]
pub struct MediaUpload {
    kind: Kind,
    source: UploadSource,
    max_bytes: u64,
}

redacted_debug!(MediaUpload);

impl MediaUpload {
    /// Upload a message image.
    pub fn image(source: UploadSource) -> Self {
        Self {
            kind: Kind::Image,
            source,
            max_bytes: IMAGE_LIMIT,
        }
    }

    /// Upload an ordinary file with a display name including its extension.
    pub fn file(
        source: UploadSource,
        file_name: impl Into<String>,
        file_type: UploadFileType,
    ) -> Self {
        Self::named(source, file_name.into(), FileFormat::Regular(file_type))
    }

    /// Upload an Ogg Opus voice clip.
    pub fn audio(
        source: UploadSource,
        file_name: impl Into<String>,
        duration: MediaDuration,
    ) -> Self {
        Self::named(source, file_name.into(), FileFormat::Audio(duration))
    }

    /// Upload an MP4 video. A cover image can be uploaded separately.
    pub fn video(
        source: UploadSource,
        file_name: impl Into<String>,
        duration: MediaDuration,
    ) -> Self {
        Self::named(source, file_name.into(), FileFormat::Video(duration))
    }

    fn named(source: UploadSource, file_name: String, format: FileFormat) -> Self {
        Self {
            kind: Kind::File { file_name, format },
            source,
            max_bytes: FILE_LIMIT,
        }
    }

    /// Lower the maximum accepted size. Zero rejects the upload before reading.
    pub fn max_bytes(mut self, limit: u64) -> Self {
        self.max_bytes = self.max_bytes.min(limit);
        self
    }

    fn validate(&self) -> Result<(), LarkError> {
        if self.max_bytes == 0 {
            return Err(LarkError::out_of_range(
                "max_bytes",
                "expected a positive byte limit",
            ));
        }
        if let Kind::File { file_name, format } = &self.kind {
            validate_name(file_name)?;
            if matches!(format, FileFormat::Audio(MediaDuration::Milliseconds(ms)) | FileFormat::Video(MediaDuration::Milliseconds(ms)) if *ms <= 0)
            {
                return Err(LarkError::out_of_range(
                    "duration",
                    "expected a positive duration in milliseconds",
                ));
            }
        }
        Ok(())
    }
}

fn validate_name(name: &str) -> Result<(), LarkError> {
    if name.trim().is_empty()
        || name.contains(['/', '\\', '"'])
        || name.contains(char::is_control)
        || !name
            .rsplit_once('.')
            .is_some_and(|(stem, ext)| !stem.trim().is_empty() && !ext.trim().is_empty())
    {
        return Err(LarkError::invalid(
            "file_name",
            "expected a file name with an extension",
        ));
    }
    Ok(())
}

fn oversized() -> LarkError {
    LarkError::out_of_range("source", "upload exceeds the byte limit")
}

fn check_size(size: u64, limit: u64) -> Result<(), LarkError> {
    if size == 0 {
        return Err(LarkError::missing(
            "source",
            "upload must contain at least one byte",
        ));
    }
    if size > limit {
        return Err(oversized());
    }
    Ok(())
}

impl V1<'_> {
    /// Upload one message attachment with a user or tenant token and
    /// `im:resource` or `im:resource:upload`. This sends at most one upload
    /// POST, with no retries or redirects. It does not send a message.
    ///
    /// The SDK checks local options before opening a file or fetching an
    /// external URL. Keep the returned attachment to retry delivery separately.
    /// A lost or incomplete receipt can follow a successful upload.
    /// For bot delivery, keep the key with the bot identity that uploaded it.
    /// Sending another owner's file can fail with platform code 230017.
    pub async fn upload(
        &self,
        upload: MediaUpload,
        option: &RequestOption,
    ) -> Result<Attachment, LarkError> {
        upload.validate()?;
        let request = match &upload.kind {
            Kind::Image => self.image.upload_request(option),
            Kind::File { .. } => self.file.upload_request(option),
        };
        request.validate_options()?;
        let data = upload.source.read(upload.max_bytes).await?;
        match upload.kind {
            Kind::Image => {
                let response = ImageResource::submit_upload(request, "message", data).await?;
                let key = response
                    .data
                    .ok_or_else(|| response.api_resp.missing_field("data"))?
                    .image_key;
                Ok(Attachment::Image(key.into_response_field(
                    &response.api_resp,
                    "data.image_key",
                )?))
            }
            Kind::File { file_name, format } => {
                let duration_ms = format.duration_ms(&data)?;
                let response = FileResource::submit_upload(
                    request,
                    format.file_type(),
                    &file_name,
                    duration_ms,
                    data,
                )
                .await?;
                let key = response
                    .data
                    .ok_or_else(|| response.api_resp.missing_field("data"))?
                    .file_key;
                let file_key = key.into_response_field(&response.api_resp, "data.file_key")?;
                Ok(match format {
                    FileFormat::Regular(_) => Attachment::File {
                        file_key,
                        file_name: Some(file_name),
                    },
                    FileFormat::Audio(_) => Attachment::Audio {
                        file_key,
                        duration_ms,
                    },
                    FileFormat::Video(_) => Attachment::Video {
                        file_key,
                        file_name: Some(file_name),
                        duration_ms,
                        cover_image_key: None,
                    },
                })
            }
        }
    }
}
