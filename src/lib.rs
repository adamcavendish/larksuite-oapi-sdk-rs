//! Lark/Feishu OpenAPI SDK for Rust.
//!
//! # Quick start
//!
//! ```rust,no_run
//! use larksuite_oapi_sdk_rs::LarkClient;
//!
//! let client = LarkClient::builder("APP_ID", "APP_SECRET").build().unwrap();
//! ```
//!
//! Upgrading from 0.4? See the
//! [migration guide](https://github.com/adamcavendish/larksuite-oapi-sdk-rs/blob/0.5.0/docs/migration-0.5.md)
//! for typed IDs, delivery receipts, error handling and feature selection.
//!
//! # Features
//!
//! - **REST services** — 56+ service modules under [`service`] covering IM, Calendar, Drive, etc.
//! - **Event dispatch** — webhook and WebSocket event routing via [`EventDispatcher`].
//! - **Typed events** — 200+ typed event structs under [`events`].
//! - **Card builder** — interactive Lark card construction via [`card`].
//! - **IM messages** — send, reply, edit, upload, download and decode received content with [service::im].
//! - **Long messages** — use `messaging` to plan byte-bounded posts, resume partial deliveries and throttle text edits.
//! - **Channel runtime** — feature-gated (`channel`) tenant-scoped admission, deduplication and observers. Enables `messaging` and `ws`.
//! - **WebSocket client** — enable `ws` to receive events over a persistent connection with `ws::WsClient`.
//! - **Axum adapter** — feature-gated (`axum`) integration for HTTP servers.

// Keep the guides standalone in rustdoc while testing their Markdown examples.
#[cfg(doctest)]
mod guide_doctests {
    #[doc = include_str!("../docs/migration-0.5.md")]
    mod migration {}

    #[doc = include_str!("../docs/identifiers.md")]
    mod identifiers {}

    #[doc = include_str!("../docs/typed-service-operations.md")]
    mod typed_service_operations {}

    #[doc = include_str!("../docs/admin-ai-usage.md")]
    mod admin_ai_usage {}

    #[doc = include_str!("../docs/agent-conversations.md")]
    mod agent_conversations {}

    #[doc = include_str!("../docs/coworker-conversations.md")]
    mod coworker_conversations {}

    #[doc = include_str!("../docs/api-errors.md")]
    mod api_errors {}

    #[doc = include_str!("../docs/application-scopes.md")]
    mod application_scopes {}

    #[doc = include_str!("../docs/attendance-user-tasks.md")]
    mod attendance_user_tasks {}

    #[doc = include_str!("../docs/base-v3-management.md")]
    mod base_v3_management {}

    #[doc = include_str!("../docs/base-v3-records.md")]
    mod base_v3_records {}

    #[doc = include_str!("../docs/bot-menus.md")]
    mod bot_menus {}

    #[doc = include_str!("../docs/base-v3-tables.md")]
    mod base_v3_tables {}

    #[doc = include_str!("../docs/base-v3-views.md")]
    mod base_v3_views {}

    #[doc = include_str!("../docs/corehr-workflows.md")]
    mod corehr_workflows {}

    #[doc = include_str!("../docs/drive-files.md")]
    mod drive_files {}

    #[doc = include_str!("../docs/drive-media-preview.md")]
    mod drive_media_preview {}

    #[doc = include_str!("../docs/cards.md")]
    mod cards {}

    #[doc = include_str!("../docs/file-downloads.md")]
    mod file_downloads {}

    #[doc = include_str!("../docs/im-chat-and-feed-groups.md")]
    mod im_chat_and_feed_groups {}

    #[doc = include_str!("../docs/mail-v1-drafts.md")]
    mod mail_drafts {}

    #[doc = include_str!("../docs/mail-v1-messages.md")]
    mod mail_messages {}

    #[doc = include_str!("../docs/mail-v1-threads.md")]
    mod mail_threads {}

    #[doc = include_str!("../docs/oauth-sso.md")]
    mod oauth_sso {}

    #[doc = include_str!("../docs/okr-comments.md")]
    mod okr_comments {}

    #[doc = include_str!("../docs/spark-apps.md")]
    mod spark_apps {}

    #[doc = include_str!("../docs/spark-sessions.md")]
    mod spark_sessions {}

    #[doc = include_str!("../docs/task-search.md")]
    mod task_search {}

    #[doc = include_str!("../docs/vc-bots.md")]
    mod vc_bots {}

    #[doc = include_str!("../docs/vc-meetings.md")]
    mod vc_meetings {}

    #[cfg(feature = "ws")]
    #[doc = include_str!("../docs/tutorial-build-a-feishu-bot.md")]
    mod bot_tutorial {}

    #[cfg(feature = "ws")]
    #[doc = include_str!("../docs/events-and-channels.md")]
    mod events_and_channels {}

    #[cfg(feature = "messaging")]
    #[doc = include_str!("../docs/long-messages.md")]
    mod long_messages {}
}

#[macro_use]
mod macros;
pub mod cache;
pub mod card;
#[cfg(feature = "channel")]
pub mod channel;
pub mod client;
pub mod config;
pub mod constants;
pub mod crypto;
pub mod dpop;
pub mod error;
pub mod event;
pub mod events;
pub mod http_handler;
pub mod id;
pub mod json;
#[cfg(feature = "messaging")]
pub mod messaging;
pub mod registration;
pub mod req;
pub mod resp;
pub mod service;
pub mod token;
pub mod url_resolver;
pub use url_resolver::PlatformUrlResolver;
pub(crate) mod transport;
#[cfg(feature = "ws")]
pub mod ws;

#[cfg(feature = "axum")]
pub mod axum_handler;

pub use cache::{Cache, LocalCache};
pub use client::{LarkClient, LarkClientBuilder};
pub use config::Config;
pub use constants::{AccessTokenType, AppType, FEISHU_BASE_URL, LARK_BASE_URL};
// Re-export http::Method so downstream crates can build ApiReq without adding http directly.
pub use crypto::{
    encrypted_event_msg, event_decrypt, event_encrypt, verify_signature_sha1,
    verify_signature_sha256,
};
pub use dpop::{
    DPoPBinding, DPoPClock, DPoPError, DPoPKey, DPoPKeyStore, DPoPMode, MemoryDPoPKeyStore,
    OffsetDPoPClock, SystemDPoPClock,
};
pub use error::{
    Base64Failure, BodyFailure, ConnectionFailure, EventError, IoError, JsonCategory, JsonError,
    JsonPhase, LarkError, OAuthRejection, ParameterError, ParameterKind, ResponseFieldFailure,
    SubmissionState, TimeoutPhase, TokenError, TransportError,
};
#[cfg(feature = "ws")]
pub use error::{WebSocketFailure, WebSocketOperation};
pub use event::{
    CallbackAction, CallbackCard, CallbackContext, CallbackFieldIssue, CallbackHandlerFn,
    CallbackOperator, CardAction, CardActionHandler, CardActionToken, CardActionTriggerRequest,
    CardActionTriggerResponse, CardHandlerFn, CardHandlerResult, CustomResp,
    CustomizedEventHandlerFn, EventBase, EventDispatcher, EventHandlerFn, EventHeader, EventReq,
    EventResp, EventV1Header, EventV2Base, EventV2Body, InlinePreview, LegacyCardActionResponse,
    PreviewUrl, Toast, ToastI18n, ToastLevel, URLPreviewGetRequest, URLPreviewGetResponse,
    WebhookCredentials, WebhookCredentialsError, WebhookCredentialsProvider,
};
pub use http::Method as HttpMethod;
pub use json::JsonValue;
pub use req::{
    ApiReq, FormDataBuilder, FormDataField, FormDataValue, PathParams, QueryParams, ReqBody,
    RequestOption,
};
pub use resp::{ApiResp, CodeError, CodeErrorInfo, RawResponse};
pub use service::go_compatibility::{
    GoCompatibility, GoCompatibilityEndpoint, GoCompatibilityEndpointMeta,
};
#[allow(deprecated)]
pub use service::go_compatibility::{GoV397, GoV397Endpoint, GoV397EndpointMeta};
pub use token::{
    AppTicketManager, AppTokenResponse, ClientAssertionProvider, ClientAssertionTenantToken,
    IssuedToken, MarketplaceAppTokenReq, MarketplaceTenantTokenReq, ResendAppTicketRequest,
    ResendAppTicketResponse, SelfBuiltAppTokenReq, SelfBuiltTenantTokenReq, TargetInfo,
    TenantTokenResponse, Token, TokenManager,
};
