use larksuite_oapi_sdk_rs::messaging::LongMessage;
use larksuite_oapi_sdk_rs::service::im::{Destination, Recipient};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID").expect("APP_ID env var required");
    let app_secret = std::env::var("APP_SECRET").expect("APP_SECRET env var required");
    let chat_id = std::env::var("CHAT_ID").expect("CHAT_ID env var required");

    let client = LarkClient::builder(app_id, app_secret).build()?;
    let source = "**First paragraph**\n\n```rust\nlet total = 2 + 2;\n```\n\nLast paragraph.";
    let mut message = LongMessage::markdown_post("en_us", "Rust SDK", source).max_bytes(48);
    if let Ok(key) = std::env::var("MESSAGE_UUID") {
        message = message.uuid(key);
    }
    let mut delivery = message.prepare(Destination::Create(Recipient::Chat(chat_id.parse()?)))?;
    let option = RequestOption::default();
    let count = delivery.parts().len();
    // Store the prepared keys and contents privately before submission.
    while delivery.next_part().is_some() {
        if let Err(error) = delivery.send_next(&client, &option).await {
            eprintln!(
                "Stopped after {} of {count} parts ({:?})",
                delivery.confirmed().len(),
                delivery.stopped()
            );
            if delivery.needs_reconciliation() {
                eprintln!("Verify the pending part with the platform before resuming.");
            }
            return Err(error.into());
        }
        println!("Accepted {} of {count} parts", delivery.confirmed().len());
    }
    Ok(())
}
