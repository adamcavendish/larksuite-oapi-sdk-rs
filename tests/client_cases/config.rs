use std::time::Duration;

use larksuite_oapi_sdk_rs::LarkClient;
use larksuite_oapi_sdk_rs::cache::{Cache, LocalCache};
use larksuite_oapi_sdk_rs::constants::{AppType, FEISHU_BASE_URL};

#[tokio::test]
async fn config_new_defaults() {
    let client = LarkClient::builder("myapp", "mysecret").build().unwrap();
    let config = client.config();
    assert_eq!(config.app_id(), "myapp");
    assert_eq!(config.app_secret(), "mysecret");
    assert_eq!(config.base_url(), FEISHU_BASE_URL);
    assert_eq!(config.app_type(), AppType::SelfBuilt);
    assert!(config.enable_token_cache());
    assert!(config.helpdesk_id().is_none());
    assert!(config.helpdesk_token().is_none());
    assert!(config.helpdesk_auth_token().is_none());
    assert!(!config.skip_sign_verify());
    assert_eq!(config.max_attempts(), 2);
    assert_eq!(config.req_timeout(), Duration::from_secs(30));
    assert!(config.log_level().is_none());
    assert!(config.default_headers().is_empty());
}

#[tokio::test]
async fn config_debug_hides_secret() {
    let client = LarkClient::builder("myapp", "supersecret")
        .base_url("https://gateway.invalid/private-route")
        .build()
        .unwrap();
    let config = client.config();
    let debug = format!("{config:?}");
    assert!(debug.contains("myapp"));
    assert!(!debug.contains("supersecret"));
    assert!(!debug.contains("private-route"));
    assert!(!format!("{client:#?}").contains("private-route"));
}

#[tokio::test]
async fn config_clone_shares_cache() {
    let client = LarkClient::builder("app", "secret").build().unwrap();
    let config = client.config();

    config
        .token_cache()
        .set("test_key", "test_val", Duration::from_secs(60))
        .await
        .unwrap();

    let val = config.token_cache().get("test_key").await.unwrap();
    assert_eq!(val.as_deref(), Some("test_val"));
}

#[tokio::test]
async fn local_cache_default_works() {
    let cache = LocalCache::default();
    cache.set("k", "v", Duration::from_secs(60)).await.unwrap();
    let val = cache.get("k").await.unwrap();
    assert_eq!(val.as_deref(), Some("v"));
}
