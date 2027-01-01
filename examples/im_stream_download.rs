use std::path::{Path, PathBuf};

use larksuite_oapi_sdk_rs::id::{FileKey, ImageKey, MessageId};
use larksuite_oapi_sdk_rs::service::im::v1::GetMessageResourceDownloadQuery;
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use tokio::io::AsyncWriteExt;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID")?;
    let app_secret = std::env::var("APP_SECRET")?;
    let message_id = MessageId::try_from(std::env::var("MESSAGE_ID")?)?;
    let file_key = std::env::var("FILE_KEY")?;
    let resource_type = std::env::var("RESOURCE_TYPE").unwrap_or_else(|_| "file".to_string());
    let max_bytes = parse_optional_u64("MAX_BYTES")?;

    let client = LarkClient::builder(app_id, app_secret).build()?;
    let option = RequestOption::default();
    let (image, file);
    let query = match resource_type.as_str() {
        "file" => {
            file = FileKey::try_from(file_key)?;
            GetMessageResourceDownloadQuery::file(&message_id, &file)
        }
        "image" => {
            image = ImageKey::try_from(file_key)?;
            GetMessageResourceDownloadQuery::image(&message_id, &image)
        }
        _ => return Err("RESOURCE_TYPE must be file or image".into()),
    };

    let mut resp = client
        .im()
        .message_resource
        .get_complete_stream_by_query(&query, &option)
        .await?;

    if let (Some(content_length), Some(max_bytes)) = (resp.content_length(), max_bytes)
        && content_length > max_bytes
    {
        return Err(
            format!("content length {content_length} exceeds MAX_BYTES limit {max_bytes}").into(),
        );
    }

    // File names and Content-Type headers returned by IM are untrusted.
    let output_path = std::env::var_os("OUTPUT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("lark-message-resource.bin"));
    let (mut pending, mut output) = PendingOutput::create(&output_path).await?;
    let mut written = 0u64;

    while let Some(chunk) = resp.next_chunk().await? {
        written = written
            .checked_add(chunk.len() as u64)
            .ok_or("download byte count overflow")?;
        if let Some(max_bytes) = max_bytes
            && written > max_bytes
        {
            return Err(format!("download exceeded MAX_BYTES limit {max_bytes}").into());
        }

        output.write_all(&chunk).await?;
    }

    output.flush().await?;
    drop(output);
    tokio::fs::rename(&pending.path, &output_path).await?;
    pending.published = true;

    println!("content_length: {:?}", resp.content_length());
    println!("bytes_written: {written}");

    Ok(())
}

fn parse_optional_u64(name: &str) -> Result<Option<u64>, Box<dyn std::error::Error>> {
    match std::env::var(name) {
        Ok(value) if !value.is_empty() => Ok(Some(value.parse()?)),
        _ => Ok(None),
    }
}

// Stage beside the destination so a failed download leaves any existing file intact.
struct PendingOutput {
    path: PathBuf,
    published: bool,
}

impl PendingOutput {
    async fn create(destination: &Path) -> std::io::Result<(Self, tokio::fs::File)> {
        let path = destination.with_file_name(format!(".{}.part", uuid::Uuid::new_v4()));
        let file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .await?;
        Ok((
            Self {
                path,
                published: false,
            },
            file,
        ))
    }
}

impl Drop for PendingOutput {
    fn drop(&mut self) {
        if !self.published {
            let path = std::mem::take(&mut self.path);
            tokio::task::spawn_blocking(move || {
                let _ = std::fs::remove_file(path);
            });
        }
    }
}
