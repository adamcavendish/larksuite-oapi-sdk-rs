use serde::{Deserialize, Serialize};

use super::GetMessageResourceDownloadQuery;
use crate::id::{FileKey, ImageKey, MessageId};

/// A resource described by a message. Metadata such as a file name is
/// untrusted. Downloading the bytes always requires an explicit request.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Attachment {
    /// An image attached directly or embedded in a post.
    Image(ImageKey),
    /// An ordinary file.
    File {
        /// File key for the download.
        file_key: FileKey,
        /// Original file name, if supplied.
        file_name: Option<String>,
    },
    /// An audio clip.
    Audio {
        /// File key for the audio.
        file_key: FileKey,
        /// Reported duration in milliseconds.
        duration_ms: Option<i64>,
    },
    /// A video with an optional cover.
    Video {
        /// File key for the video.
        file_key: FileKey,
        /// Original file name, if supplied.
        file_name: Option<String>,
        /// Reported duration in milliseconds.
        duration_ms: Option<i64>,
        /// Image key for an independently retrievable cover.
        cover_image_key: Option<ImageKey>,
    },
    /// A sticker. The message resource API does not document a sticker type.
    Sticker(FileKey),
}

redacted_debug!(Attachment);

impl Attachment {
    /// Prepare a request for the resource belonging to this message.
    /// Stickers do not have a documented message resource download.
    pub fn download<'a>(
        &'a self,
        message_id: &'a MessageId,
    ) -> Option<GetMessageResourceDownloadQuery<'a>> {
        match self {
            Self::Image(key) => Some(GetMessageResourceDownloadQuery::image(message_id, key)),
            Self::File { file_key, .. }
            | Self::Audio { file_key, .. }
            | Self::Video { file_key, .. } => {
                Some(GetMessageResourceDownloadQuery::file(message_id, file_key))
            }
            Self::Sticker(_) => None,
        }
    }
}
