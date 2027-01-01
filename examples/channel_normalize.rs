use std::time::Duration;

use larksuite_oapi_sdk_rs::channel::Channel;
use larksuite_oapi_sdk_rs::service::im::DecodeOptions;
use larksuite_oapi_sdk_rs::{EventDispatcher, LarkClient, LarkError};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID").expect("APP_ID env var required");
    let app_secret = std::env::var("APP_SECRET").expect("APP_SECRET env var required");
    let verification_token = std::env::var("VERIFICATION_TOKEN").unwrap_or_default();
    let encrypt_key = std::env::var("ENCRYPT_KEY").unwrap_or_default();

    let client = LarkClient::builder(app_id, app_secret).build()?;
    let dispatcher = EventDispatcher::new(verification_token, encrypt_key);

    let channel = Channel::builder(&client, dispatcher)
        .on_ready(|| println!("channel connected"))
        .on_message(|message| async move {
            println!("received {} message", message.message_type);
            let content = message.decode_content(&DecodeOptions::default())?;
            for attachment in content.attachments() {
                if attachment.download(&message.message_id).is_some() {
                    println!("downloadable message attachment");
                }
            }
            Ok::<(), LarkError>(())
        })
        .build()?;

    // Use the application's shutdown signal in place of this example timer.
    let control = channel.control();
    let mut running = tokio::spawn(channel.start());
    tokio::select! {
        result = &mut running => result??,
        _ = tokio::time::sleep(Duration::from_secs(60)) => {
            control.close_and_wait().await;
            running.await??;
        }
    }

    Ok(())
}
