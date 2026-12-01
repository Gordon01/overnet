//! Caller-supplied limits and timer policy for a session.
//!
//! `SessionConfig` sets the common defaults; `RecoveryMode` selects RM0 or RM1
//! when the `rm1` feature is enabled.

use std::time::Duration;

/// Timer and flow-control policy; all values are supplied by the caller.
#[derive(Clone, Debug)]
pub struct SessionConfig {
    pub session_credit: u64,
    pub stream_credit: u64,
    pub max_datagram_size: usize,
    pub keepalive_interval: Duration,
    pub keepalive_timeout: Duration,
    pub drain_timeout: Duration,
    pub rekey_interval: Duration,
    #[cfg(feature = "rm1")]
    pub recovery_mode: RecoveryMode,
    #[cfg(feature = "rm1")]
    pub max_retransmit_bytes: usize,
    #[cfg(feature = "rm1")]
    pub rm1_hold_timeout: Duration,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            session_credit: 1024 * 1024,
            stream_credit: 64 * 1024,
            max_datagram_size: 1200,
            keepalive_interval: Duration::from_secs(15),
            keepalive_timeout: Duration::from_secs(45),
            drain_timeout: Duration::from_secs(30),
            rekey_interval: Duration::from_secs(60 * 60),
            #[cfg(feature = "rm1")]
            recovery_mode: RecoveryMode::Rm0,
            #[cfg(feature = "rm1")]
            max_retransmit_bytes: 256 * 1024,
            #[cfg(feature = "rm1")]
            rm1_hold_timeout: Duration::from_secs(30),
        }
    }
}

/// Recovery behavior when compiled with the `rm1` feature.
#[cfg(feature = "rm1")]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RecoveryMode {
    #[default]
    Rm0,
    Rm1,
}
