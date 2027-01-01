//! Shared building blocks for typed event payloads.
//!
//! Most event modules need the same user-identity struct and the same handler
//! adapter that turns a typed handler into the raw `crate::JsonValue` callback
//! the dispatcher stores. They live here so each module re-exports or references
//! them instead of redefining them.

use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use crate::error::LarkError;

pub use crate::id::UserIdentity;

/// A list of user identities, used by events that target multiple users.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[non_exhaustive]
pub struct UserIdentityList {
    #[serde(default)]
    pub user_id_list: Vec<UserIdentity>,
}

pub(crate) fn decode_payload<T>(val: crate::JsonValue) -> Result<T, LarkError>
where
    T: for<'de> serde::Deserialize<'de>,
{
    serde_json::from_value(val.into())
        .map_err(|e| crate::EventError::Payload(crate::JsonError::decode(e).redacted()).into())
}

/// Adapt a typed event handler into the raw `crate::JsonValue` callback the
/// dispatcher stores. Deserialization failures surface as [`LarkError::Event`].
pub(crate) fn wrap_handler<T, F, Fut>(
    handler: F,
) -> impl Fn(crate::JsonValue) -> Pin<Box<dyn Future<Output = Result<(), LarkError>> + Send>>
+ Send
+ Sync
+ 'static
where
    T: for<'de> serde::Deserialize<'de> + Send + 'static,
    F: Fn(T) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<(), LarkError>> + Send + 'static,
{
    move |val: crate::JsonValue| match decode_payload(val) {
        Ok(typed) => {
            Box::pin(handler(typed)) as Pin<Box<dyn Future<Output = Result<(), LarkError>> + Send>>
        }
        Err(e) => Box::pin(async move { Err(e) }),
    }
}
