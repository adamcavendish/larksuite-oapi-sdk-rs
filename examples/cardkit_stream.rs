//! Live example. The caller supplies an unused checkpoint directory in a
//! private location. A second run with the same path stops before any I/O
//! to Lark. See docs/cards.md for reconciling an interrupted submission.

use std::env;
use std::fs::{self, DirBuilder, File};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use larksuite_oapi_sdk_rs::card::cardkit::{
    CardContentStream, CardDelivery, IdempotencyKey, StreamStatus,
};
use larksuite_oapi_sdk_rs::card::v2::{Body, Card, CardDocument, Config, Element, Markdown};
use larksuite_oapi_sdk_rs::id::ChatId;
use larksuite_oapi_sdk_rs::service::im::{Destination, Recipient};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use serde::Serialize;
use tokio::task::spawn_blocking;
use uuid::Uuid;

// Replace this storage with an application transaction in a multi-worker service.
fn reserve_directory(directory: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o700);
    builder.create(directory)?;
    #[cfg(unix)]
    File::open(
        directory
            .canonicalize()?
            .parent()
            .ok_or(io::ErrorKind::InvalidInput)?,
    )?
    .sync_all()?;
    Ok(())
}

async fn checkpoint(
    directory: &Path,
    state: &impl Serialize,
) -> Result<(), Box<dyn std::error::Error>> {
    let bytes = serde_json::to_vec(state)?;
    let directory = directory.to_owned();
    spawn_blocking(move || -> io::Result<()> {
        let staged = directory.join("state.tmp");
        let mut file = File::create_new(&staged)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(staged, directory.join("state.json"))?;
        #[cfg(unix)]
        File::open(directory)?.sync_all()?;
        Ok(())
    })
    .await??;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = LarkClient::builder(env::var("APP_ID")?, env::var("APP_SECRET")?).build()?;
    let option = RequestOption::default();
    let chat_id = ChatId::try_from(env::var("CHAT_ID")?)?;
    let document = CardDocument::new(
        Card::new()
            .config(Config::new().update_multi().streaming_mode(true))
            .body(Body::new().element(Element::Markdown(
                Markdown::new("Preparing").element_id("stream_content"),
            ))),
    )?;

    // Creation has no UUID. An empty directory signals a possible interruption
    // during creation and must be investigated before another attempt.
    let directory = PathBuf::from(env::var("CARDKIT_CHECKPOINT_DIR")?);
    let reserved = directory.clone();
    spawn_blocking(move || reserve_directory(&reserved)).await??;
    let mut delivery = CardDelivery::create(
        &client,
        &document,
        Destination::Create(Recipient::Chat(chat_id)),
        Uuid::new_v4().to_string(),
        &option,
    )
    .await?;
    checkpoint(&directory, &delivery).await?;
    delivery.prepare_delivery()?;
    checkpoint(&directory, &delivery).await?;
    let sent = delivery.submit(&client, &option).await;
    checkpoint(&directory, &delivery).await?;
    sent?;

    let mut stream = CardContentStream::new(
        delivery,
        "stream_content".parse()?,
        Duration::from_millis(250),
    )?;
    stream.push(
        "Preparing sources",
        IdempotencyKey::new(Uuid::new_v4().to_string())?,
    )?;
    if stream.is_due() && stream.prepare_flush()? {
        checkpoint(&directory, &stream).await?;
        let result = stream.flush(&client, &option).await;
        checkpoint(&directory, &stream).await?;
        result?;
    }

    stream.push(
        "Preparing sources complete",
        IdempotencyKey::new(Uuid::new_v4().to_string())?,
    )?;
    stream.prepare_finish(IdempotencyKey::new(Uuid::new_v4().to_string())?)?;
    checkpoint(&directory, &stream).await?;
    // Each step sends at most one write. Stop on the first failure.
    while stream.status() != StreamStatus::Finished {
        let result = stream.finish_step(&client, &option).await;
        checkpoint(&directory, &stream).await?;
        result?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use larksuite_oapi_sdk_rs::card::cardkit::CardKitUpdateSession;

    use super::*;

    #[tokio::test]
    async fn restarting_preserves_the_last_complete_checkpoint() {
        let directory = env::temp_dir().join(format!("cardkit-{}", Uuid::new_v4()));
        reserve_directory(&directory).unwrap();
        let state = directory.join("state.json");
        let staged = directory.join("state.tmp");
        let mut session = CardKitUpdateSession::new("card-1".parse().unwrap());
        checkpoint(&directory, &session).await.unwrap();
        session
            .prepare_content(
                &"answer".parse().unwrap(),
                "complete text",
                IdempotencyKey::new("first").unwrap(),
            )
            .unwrap();
        checkpoint(&directory, &session).await.unwrap();
        assert_eq!(
            reserve_directory(&directory).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        session.confirm_not_applied().unwrap();
        File::create_new(&staged).unwrap();
        assert!(checkpoint(&directory, &session).await.is_err());
        let recovered: CardKitUpdateSession =
            serde_json::from_slice(&fs::read(&state).unwrap()).unwrap();
        assert!(recovered.is_unconfirmed());
        fs::remove_file(staged).unwrap();
        fs::remove_file(state).unwrap();
        fs::remove_dir(directory).unwrap();
    }
}
