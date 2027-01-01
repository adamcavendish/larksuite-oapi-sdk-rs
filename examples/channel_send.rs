use larksuite_oapi_sdk_rs::service::im::{
    Destination, OutboundContent, PostBody, Recipient, RichPost, SendMessage,
};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID").expect("APP_ID env var required");
    let app_secret = std::env::var("APP_SECRET").expect("APP_SECRET env var required");
    let chat_id = std::env::var("CHAT_ID").expect("CHAT_ID env var required");

    let client = LarkClient::builder(app_id, app_secret).build()?;
    let messaging = client.channel_messaging();

    let post = RichPost::new(
        "en_us",
        PostBody::new("Rust SDK").markdown("**Hello from channel messaging**"),
    );
    let mut message = SendMessage::new(
        Destination::Create(Recipient::Chat(chat_id.parse()?)),
        OutboundContent::post(post),
    );
    if let Ok(key) = std::env::var("MESSAGE_UUID") {
        message = message.uuid(key);
    }
    let receipt = messaging.send(&message, &RequestOption::default()).await?;
    println!("Message accepted (HTTP {})", receipt.api_resp().status_code);
    Ok(())
}
