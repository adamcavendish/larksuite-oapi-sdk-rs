use larksuite_oapi_sdk_rs::registration::{
    AppAddons, AppAddonsCallbacks, AppAddonsEventItems, AppAddonsEvents, AppAddonsScopes,
    AppPreset, Options, STATUS_DOMAIN_SWITCHED, register_app,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let avatar = std::env::var("APP_AVATAR_URL").ok().into_iter().collect();
    let create_only = std::env::var("CREATE_ONLY").is_ok_and(|value| {
        value == "1" || value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("yes")
    });

    let result = register_app(Options {
        source: "example".to_string(),
        domain: std::env::var("REGISTRATION_DOMAIN").unwrap_or_default(),
        lark_domain: std::env::var("REGISTRATION_LARK_DOMAIN").unwrap_or_default(),
        app_preset: Some(AppPreset {
            avatar,
            name: "Rust SDK {user}".to_string(),
            desc: "Created from larksuite-oapi-sdk-rs".to_string(),
        }),
        addons: Some(AppAddons {
            preset: None,
            scopes: AppAddonsScopes {
                tenant: vec!["im:message:send_as_bot".to_string()],
                user: vec!["calendar:calendar:read".to_string()],
            },
            events: AppAddonsEvents {
                items: AppAddonsEventItems {
                    tenant: vec!["im.message.receive_v1".to_string()],
                    user: Vec::new(),
                },
            },
            callbacks: AppAddonsCallbacks {
                items: vec!["card.action.trigger".to_string()],
            },
        }),
        create_only,
        app_id: std::env::var("EXISTING_APP_ID").unwrap_or_default(),
        on_qr_code: Box::new(|info| {
            println!("open or scan this URL: {}", info.url);
            println!("expires in {} seconds", info.expire_in);
        }),
        on_status_change: Some(Box::new(|info| {
            if info.status == STATUS_DOMAIN_SWITCHED {
                println!("Continuing registration on Lark immediately.");
            } else {
                println!(
                    "Registration {}. Poll interval is {} seconds, subject to expiry.",
                    info.status, info.interval
                );
            }
        })),
    })
    .await?;

    // Only a successful registration reaches this point. Pass result.client_id
    // and result.client_secret directly to your application's credential store.
    println!("Registration approved. Store the returned credentials securely.");
    if let Some(user_info) = result.user_info {
        println!("Tenant brand {}", user_info.tenant_brand);
    }

    Ok(())
}
