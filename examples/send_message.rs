use larksuite_oapi_sdk_rs::id::ChatId;
use larksuite_oapi_sdk_rs::service::im::v1::{
    Destination, OutboundContent, Recipient, SendMessage,
};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID").expect("APP_ID env var required");
    let app_secret = std::env::var("APP_SECRET").expect("APP_SECRET env var required");
    let chat_id = ChatId::try_from(std::env::var("CHAT_ID")?)?;

    let client = LarkClient::builder(&app_id, &app_secret).build()?;

    let option = RequestOption::default();

    let message = SendMessage::new(
        Destination::Create(Recipient::Chat(chat_id)),
        OutboundContent::text("Hello from larksuite-oapi-sdk-rs!"),
    );
    client.im().message.send(&message, &option).await?;
    println!("Message sent");
    Ok(())
}
