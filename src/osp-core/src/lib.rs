//! Transport-independent OSP negotiation, session state, and logical frames.
//!
//! The crate is sans-IO: adapters provide authenticated channel bindings,
//! entitlement and resumption verification, packet numbers, and a monotonic
//! clock. `Session` is the main entry point; no payment or transport operation
//! is performed here.

mod auth;
pub mod cbor;
mod config;
mod frame;
mod negotiation;
mod session;
mod types;

pub use auth::{
    AuthFailureCode, EntitlementContext, EntitlementVerifier, ResumptionTicket, ResumptionVerifier,
};
#[cfg(feature = "rm1")]
pub use config::RecoveryMode;
pub use config::SessionConfig;
pub use frame::{Control, CreditScope, Frame};
pub use negotiation::{Capability, Negotiated, Offer, TranscriptBinding, Verification, Version};
pub use session::{Error, Session, State};
pub use types::{Clock, FlowId, PacketNumber, PoolId, SessionId, StreamId, Target, Timestamp};

#[cfg(test)]
mod tests;
