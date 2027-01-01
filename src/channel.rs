//! Opt-in admission, tenant identity and delivery state for inbound events.
//! Use the IM service for single messages, uploads and downloads.

mod builder;
mod handler;
mod identity;
mod policy;
mod runtime;
mod state;
mod types;
mod util;

pub use builder::ChannelBuilder;
pub use identity::{BotIdentity, BotIdentityCacheConfig};
pub use policy::{ChannelPolicy, DmMode};
pub use runtime::Channel;
pub use types::{
    BotMembership, BotMembershipAction, ChannelContext, ChannelDecision, ChannelEvent,
    ChannelMention, ChannelSender, NormalizedCardAction, NormalizedMessage, NormalizedReaction,
    ReactionAction, RejectEvent, RejectReason,
};

#[cfg(test)]
mod tests;
