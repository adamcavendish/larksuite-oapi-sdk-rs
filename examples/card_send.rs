use larksuite_oapi_sdk_rs::card::v1::{Card, CardDocument, Div, Element, Header, Text};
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

    let card = CardDocument::new(Card::new().header(Header::new("Release health")).element(
        Element::Div(Div::new(Text::lark_md("**All systems ready**"))),
    ))?;
    let body = SendMessage::new(
        Destination::Create(Recipient::Chat(chat_id)),
        OutboundContent::card(&card)?,
    );

    let client = LarkClient::builder(app_id, app_secret).build()?;
    client
        .im()
        .message
        .send(&body, &RequestOption::default())
        .await?;

    println!("Message sent");
    Ok(())
}
