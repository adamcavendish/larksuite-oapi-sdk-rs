use larksuite_oapi_sdk_rs::id::ChatId;
use larksuite_oapi_sdk_rs::service::im::{ListMessageQuery, MessageOrder};
use larksuite_oapi_sdk_rs::{LarkClient, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app_id = std::env::var("APP_ID")?;
    let app_secret = std::env::var("APP_SECRET")?;
    let chat_id = ChatId::try_from(std::env::var("CHAT_ID")?)?;
    let start_time = std::env::var("START_TIME")
        .ok()
        .map(|s| s.parse::<i64>())
        .transpose()?;
    let end_time = std::env::var("END_TIME")
        .ok()
        .map(|s| s.parse::<i64>())
        .transpose()?;
    let page_token = std::env::var("PAGE_TOKEN").ok();

    let client = LarkClient::builder(app_id, app_secret).build()?;
    let option = RequestOption::default();

    let query = ListMessageQuery::chat(&chat_id)
        .start_time_seconds(start_time)
        .end_time_seconds(end_time)
        .order(MessageOrder::Descending)
        .page_size(20)
        .page_token(page_token.as_deref());

    let resp = client.im().message.list_by_query(&query, &option).await?;

    let page = resp.into_data()?;
    let count = page.items.as_deref().unwrap_or_default().len();
    println!("Read {count} messages");
    if page.has_more == Some(true) {
        println!("More messages are available");
    }
    Ok(())
}
