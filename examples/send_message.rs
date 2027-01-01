use larksuite_oapi_sdk_rs::id::ChatId;
use larksuite_oapi_sdk_rs::service::im::v1::{CreateMessageReqBody, Recipient};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID").expect("APP_ID env var required");
    let app_secret = std::env::var("APP_SECRET").expect("APP_SECRET env var required");
    let chat_id = ChatId::try_from(std::env::var("CHAT_ID")?)?;

    let client = LarkClient::builder(&app_id, &app_secret).build()?;

    let option = RequestOption::default();

    let body = CreateMessageReqBody {
        receive_id: Recipient::Chat(chat_id),
        msg_type: Some("text".to_string()),
        content: Some(r#"{"text":"Hello from larksuite-oapi-sdk-rs!"}"#.to_string()),
        uuid: None,
    };

    let resp = client.im().message.create(&body, &option).await?;

    resp.data
        .as_ref()
        .ok_or("missing send data")?
        .message_id
        .require()?;
    println!("Message sent");
    Ok(())
}
