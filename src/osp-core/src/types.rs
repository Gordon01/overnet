//! Shared identifiers, stream targets, and injected monotonic time.
//!
//! `SessionId`, `StreamId`, `FlowId`, `PacketNumber`, and `Target` describe
//! protocol values; `Clock` supplies time without coupling to a runtime.

use std::net::IpAddr;
use std::time::Duration;

/// A 128-bit session identifier supplied by the secure-channel adapter.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SessionId(pub [u8; 16]);

/// A logical stream identifier, scoped to a session.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct StreamId(pub u64);

/// A logical UDP association identifier, scoped to a session.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct FlowId(pub u64);

/// The identifier of the pool that issued an entitlement.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PoolId(pub [u8; 32]);

/// A per-session packet number supplied by the transport adapter.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct PacketNumber(pub u64);

/// A monotonic timestamp; its epoch is defined by the injected clock.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Timestamp(pub Duration);

impl Timestamp {
    pub fn from_millis(milliseconds: u64) -> Self {
        Self(Duration::from_millis(milliseconds))
    }

    pub(crate) fn elapsed_since(self, earlier: Self) -> Duration {
        self.0.saturating_sub(earlier.0)
    }

    pub(crate) fn after(self, duration: Duration) -> Self {
        Self(self.0.saturating_add(duration))
    }
}

/// A source of monotonic time for timers and entitlement checks.
pub trait Clock {
    fn now(&self) -> Timestamp;
}

/// A stream target. Hostnames are resolved by the exit, not the client.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Target {
    Hostname { hostname: String, port: u16 },
    Ip { address: IpAddr, port: u16 },
}
