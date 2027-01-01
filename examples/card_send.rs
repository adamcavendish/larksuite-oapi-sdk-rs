use larksuite_oapi_sdk_rs::card::v1::{Card, CardDocument, Div, Element, Header, Text};
use larksuite_oapi_sdk_rs::id::ChatId;
use larksuite_oapi_sdk_rs::service::im::v1::{CreateMessageReqBody, Recipient};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID").expect("APP_ID env var required");
    let app_secret = std::env::var("APP_SECRET").expect("APP_SECRET env var required");
    let chat_id = ChatId::try_from(std::env::var("CHAT_ID")?)?;

    let card = CardDocument::new(Card::new().header(Header::new("Release health")).element(
        Element::Div(Div::new(Text::lark_md("**All systems ready**"))),
    ))?;
    let body = CreateMessageReqBody::interactive_card(Recipient::Chat(chat_id), &card)?;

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
