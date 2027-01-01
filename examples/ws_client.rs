use std::time::Duration;

use larksuite_oapi_sdk_rs::event::EventDispatcher;
use larksuite_oapi_sdk_rs::events::im::P2MessageReceiveV1;
use larksuite_oapi_sdk_rs::service::im::v1::{CreateMessageReqBody, Recipient};
use larksuite_oapi_sdk_rs::{LarkClient, LarkError, RequestOption};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let app_id = std::env::var("APP_ID").expect("APP_ID env var required");
    let app_secret = std::env::var("APP_SECRET").expect("APP_SECRET env var required");

    let client = LarkClient::builder(&app_id, &app_secret).build()?;

    // Keep the SDK event handler short: the WebSocket client can acknowledge
    // delivery as soon as the event is queued. A worker performs outbound I/O.
    let (event_tx, mut event_rx) = tokio::sync::mpsc::channel::<P2MessageReceiveV1>(128);
    let worker_client = client.clone();
    let worker = tokio::spawn(async move {
        while let Some(event) = event_rx.recv().await {
            if event.message.message_type != "text" {
                continue;
            }

            let Ok(ids) = event.message.identifiers() else {
                eprintln!("[worker] invalid message identifiers");
                continue;
            };
            let Some(chat_id) = ids.chat_id() else {
                eprintln!("[worker] missing chat ID");
                continue;
            };

            let body = CreateMessageReqBody {
                receive_id: Recipient::Chat(chat_id.clone()),
                msg_type: Some("text".to_string()),
                content: Some(r#"{"text":"Hello from the queued worker!"}"#.to_string()),
                // Keep retries for the same inbound message idempotent.
                uuid: Some(format!("reply-{}", ids.message_id().as_str())),
            };

            match worker_client
                .im()
                .message
                .create(&body, &RequestOption::default())
                .await
            {
                Ok(response) if response.success() => {
                    println!("[worker] reply sent");
                }
                Ok(response) => {
                    eprintln!("[worker] reply rejected: {:?}", response.code_error);
                }
                Err(error) => {
                    eprintln!("[worker] reply failed: {error}");
                }
            }
        }
    });

    let dispatcher = EventDispatcher::new("", "").on_p2_im_message_receive_v1(
        move |event: P2MessageReceiveV1| {
            let event_tx = event_tx.clone();
            async move {
                event_tx
                    .try_send(event)
                    .map_err(|_| LarkError::Event(larksuite_oapi_sdk_rs::EventError::Handler))
            }
        },
    );

    let mut ws_client = client
        .ws_client(dispatcher)
        .on_ready(|| println!("websocket connected"))
        .on_disconnected(|| eprintln!("websocket disconnected"))
        .on_error(|error| eprintln!("websocket error: {error}"));
    if let Ok(channel_tag) = std::env::var("WS_CHANNEL_TAG") {
        ws_client = ws_client.channel_tag(channel_tag);
    }
    let user_access_token = std::env::var("USER_ACCESS_TOKEN").ok();
    let control = user_access_token.as_ref().map(|_| ws_client.control());

    println!("starting ws client (Ctrl+C to stop)...");
    let ws_task = tokio::spawn(ws_client.start());

    if let (Some(control), Some(user_access_token)) = (control, user_access_token) {
        while control.connection_id().is_none() {
            if ws_task.is_finished() {
                ws_task.await??;
                worker.await?;
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        control.attach_user(&user_access_token).await?;
        println!("trusted user channel attached");
    }

    ws_task.await??;
    worker.await?;

    Ok(())
}
