use larksuite_oapi_sdk_rs::card::cardkit::{self, CardEntityMessage, IdempotencyKey};
use larksuite_oapi_sdk_rs::card::v2::{Body, Card, CardDocument, Config, Element, Markdown};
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

    let document = CardDocument::new(
        Card::new()
            .config(Config::new().update_multi().streaming_mode(true))
            .body(Body::new().element(Element::Markdown(
                Markdown::new("Preparing").element_id("stream_content"),
            ))),
    )?;
    let client = LarkClient::builder(app_id, app_secret).build()?;
    let option = RequestOption::default();
    let cardkit_document = cardkit::CardDocument::from(&document);
    let created = client
        .cardkit_cards()
        .create(&cardkit_document, &option)
        .await?;
    let card_id = created.card_id()?.clone();
    let entity = CardEntityMessage::new(card_id.clone());
    let message = SendMessage::new(
        Destination::Create(Recipient::Chat(chat_id)),
        OutboundContent::card(&entity)?,
    );
    client.im().message.send(&message, &option).await?;

    let mut updates = client.cardkit_cards().update_session(card_id);
    let mut stream = updates.content_stream("stream_content".parse()?);
    stream
        .replace(
            "Preparing complete",
            &IdempotencyKey::new("release-health-content-1")?,
            &option,
        )
        .await?;
    Ok(())
}
