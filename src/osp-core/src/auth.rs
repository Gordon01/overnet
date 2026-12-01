//! Adapter-facing entitlement and resumption verification contracts.
//!
//! `EntitlementVerifier` and `ResumptionVerifier` keep cryptographic and replay
//! policy outside the core; `AuthFailureCode` exposes only coarse failures.

use crate::types::{PoolId, SessionId, Timestamp};

/// Coarse entitlement and resumption rejection categories.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthFailureCode {
    Invalid,
    Expired,
    WrongPool,
    Replayed,
}

/// Values the entitlement verifier must bind to its verification decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EntitlementContext {
    pub pool_id: PoolId,
    pub session_id: SessionId,
    pub now: Timestamp,
}

/// Adapter-owned signature, validity, pool, and replay checks.
///
/// Implementations must reject invalid signatures, wrong pools, certificates
/// outside their validity window, and a certificate already used for this
/// session. Errors are deliberately coarse.
pub trait EntitlementVerifier {
    fn verify(
        &mut self,
        certificate: &[u8],
        context: EntitlementContext,
    ) -> Result<(), AuthFailureCode>;
}

/// Opaque adapter-authenticated resumption data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResumptionTicket {
    pub session_id: SessionId,
    pub pool_id: PoolId,
    pub expires_at: Timestamp,
    pub opaque: Vec<u8>,
}

/// Adapter-owned authentication and replay check for resumption tickets.
pub trait ResumptionVerifier {
    fn verify(&mut self, ticket: &ResumptionTicket, now: Timestamp) -> Result<(), AuthFailureCode>;
}
