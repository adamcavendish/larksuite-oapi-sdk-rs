//! Explicit multi-message workflows. Enable the `messaging` feature without
//! enabling WebSocket support. Use [LongMessage] to prepare all parts before
//! sending, or [StreamUpdate] to edit one existing text message.

mod delivery;
mod long_message;
mod split;
mod stream;

pub use delivery::{Delivery, PartConfirmation};
pub use long_message::{LongMessage, MessagePart};
pub use stream::StreamUpdate;
