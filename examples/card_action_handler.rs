//! Run a synthetic button click through an authenticated HTTP dispatcher.
//! All IDs, the token and the local outbox are for this offline example.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use larksuite_oapi_sdk_rs::card::v2;
use larksuite_oapi_sdk_rs::{
    CardActionTriggerRequest, CardActionTriggerResponse, EventDispatcher, EventReq, LarkError,
    Toast, ToastLevel,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TicketAction {
    Assign { ticket: u32, revision: u32 },
    Dismiss,
}

enum Outcome {
    Queued,
    Duplicate,
}

// Publish a complete file once per application event. The worker consumes
// only *.job files and keeps the deduplication record after processing.
// Use a transactional outbox with durable storage in a multi-host service.
fn enqueue(dir: &Path, event_id: &str, action: TicketAction) -> io::Result<Outcome> {
    let pending = dir.join(Uuid::new_v4().to_string());
    let mut file = File::create_new(&pending)?;
    file.write_all(&serde_json::to_vec(&action)?)?;
    file.sync_all()?;
    drop(file);

    let job = dir.join(format!("{}.job", hex::encode(event_id)));
    let outcome = match fs::hard_link(&pending, job) {
        Ok(()) => Outcome::Queued,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Outcome::Duplicate,
        Err(error) => return Err(error),
    };
    fs::remove_file(pending)?;
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    Ok(outcome)
}

async fn respond(
    request: CardActionTriggerRequest,
    dir: PathBuf,
) -> Result<CardActionTriggerResponse, LarkError> {
    let ack = CardActionTriggerResponse::acknowledge();
    let denied = || Toast::new("This action is unavailable.").map(|t| t.level(ToastLevel::Warning));
    let (Some(actor), Some(context), Some(action), Some(event_id)) = (
        request.operator,
        request.context,
        request.action,
        request.event_id,
    ) else {
        return Ok(ack.toast(denied()?));
    };
    // Check against trusted application state. Do not authorize from the
    // button value or assume the actor and the app share a tenant.
    if request.app_tenant_key.as_deref() != Some("tenant_example")
        || actor.tenant_key.as_deref() != Some("tenant_example")
        || event_id.trim().is_empty()
        || actor
            .open_id
            .valid()
            .is_none_or(|id| id.as_str() != "ou_owner")
        || context
            .open_message_id
            .valid()
            .is_none_or(|id| id.as_str() != "om_ticket")
        || action.tag()? != Some("button")
    {
        return Ok(ack.toast(denied()?));
    }
    let command: TicketAction = action.decode_value()?;
    match command {
        TicketAction::Dismiss => return Ok(ack),
        TicketAction::Assign {
            ticket: 7,
            revision: 2,
        } => {}
        TicketAction::Assign { .. } => return Ok(ack.toast(denied()?)),
    }

    // Reserve time for the reply. A timeout can race a completed write.
    // Reconcile by event ID before retrying or reporting success.
    let task = tokio::task::spawn_blocking(move || enqueue(&dir, &event_id, command));
    let toast = match tokio::time::timeout(Duration::from_secs(1), task).await {
        Ok(Ok(Ok(Outcome::Queued))) => Toast::new("Assignment queued.")?.level(ToastLevel::Success),
        Ok(Ok(Ok(Outcome::Duplicate))) => Toast::new("Already queued.")?,
        _ => Toast::new("Could not confirm the assignment.")?.level(ToastLevel::Error),
    };
    Ok(ack.toast(toast))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let button = v2::Button::new(v2::Text::plain("Assign")).behavior(v2::Behavior::callback_typed(
        &TicketAction::Assign {
            ticket: 7,
            revision: 2,
        },
    )?);
    let document = v2::CardDocument::new(
        v2::Card::new()
            .config(v2::Config::new().update_multi())
            .body(v2::Body::new().element(v2::Element::Button(button))),
    )?;
    let card = serde_json::to_value(&document)?;
    let payload = serde_json::json!({
        "schema":"2.0",
        "header":{
            "event_id":"example-delivery", "event_type":"card.action.trigger",
            "token":"example-verification-token", "tenant_key":"tenant_example"
        },
        "event":{
            "operator":{"open_id":"ou_owner", "tenant_key":"tenant_example"},
            "context":{"open_message_id":"om_ticket"},
            "action":{"tag":"button", "value":card["body"]["elements"][0]["behaviors"][0]["value"]}
        }
    });
    let dir = std::env::temp_dir().join(format!("callback-example-{}", Uuid::new_v4()));
    fs::create_dir(&dir)?;
    let outbox = dir.clone();
    let dispatcher = EventDispatcher::new("example-verification-token", "")
        .on_card_action_trigger(move |request| respond(request, outbox.clone()));
    let click =
        async |payload: &serde_json::Value| -> Result<serde_json::Value, serde_json::Error> {
            let reply = dispatcher
                .handle(EventReq {
                    headers: Default::default(),
                    body: serde_json::to_vec(&payload)?,
                    request_uri: "/webhook".into(),
                })
                .await;
            assert_eq!(reply.status_code, 200);
            serde_json::from_slice(&reply.body)
        };
    assert_eq!(click(&payload).await?["toast"]["type"], "success");
    assert_eq!(click(&payload).await?["toast"]["type"], "info");
    let mut stale = payload.clone();
    stale["header"]["event_id"] = "stale-action".into();
    stale["event"]["action"]["value"]["revision"] = 1.into();
    assert_eq!(click(&stale).await?["toast"]["type"], "warning");
    let mut dismiss = payload.clone();
    dismiss["header"]["event_id"] = "dismiss-action".into();
    dismiss["event"]["action"]["value"] = serde_json::to_value(TicketAction::Dismiss)?;
    assert_eq!(click(&dismiss).await?, serde_json::json!({}));
    assert_eq!(fs::read_dir(&dir)?.count(), 1);
    // This simulation has no worker. Discard just its temporary outbox.
    fs::remove_dir_all(dir)?;
    let mut unavailable = payload;
    unavailable["header"]["event_id"] = "outbox-unavailable".into();
    assert_eq!(click(&unavailable).await?["toast"]["type"], "error");
    println!("Queued one assignment and acknowledged a duplicate.");
    Ok(())
}
