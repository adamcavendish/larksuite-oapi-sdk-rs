use larksuite_oapi_sdk_rs::card::template::TemplateMessage;
use larksuite_oapi_sdk_rs::id::ChatId;
use larksuite_oapi_sdk_rs::service::im::v1::{CreateMessageReqBody, Recipient};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};
use serde::Serialize;

#[derive(Serialize)]
struct TemplateVariables {
    title: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID").expect("APP_ID env var required");
    let app_secret = std::env::var("APP_SECRET").expect("APP_SECRET env var required");
    let chat_id = ChatId::try_from(std::env::var("CHAT_ID")?)?;
    let template_id = std::env::var("CARD_TEMPLATE_ID").expect("CARD_TEMPLATE_ID env var required");

    let template = TemplateMessage::with_variables(
        template_id.parse()?,
        TemplateVariables {
            title: std::env::var("CARD_TEMPLATE_TITLE").unwrap_or_else(|_| "Release health".into()),
        },
    )?;
    let body = CreateMessageReqBody::interactive_card(Recipient::Chat(chat_id), &template)?;

    let client = LarkClient::builder(app_id, app_secret).build()?;
    let response = client
        .im()
        .message
        .create(&body, &RequestOption::default())
        .await?;

    response
        .data
        .as_ref()
        .ok_or("missing send data")?
        .message_id
        .require()?;
    println!("Message sent");
    Ok(())
}
