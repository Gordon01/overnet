//! Channel authentication, transcript-bound negotiation, and authorization.
//!
//! `TranscriptBinding` and `EntitlementVerifier` support the transition from
//! channel setup to an active `Session`; verification is adapter-provided.

use super::{Error, Session, State, TimerState};
use crate::auth::{AuthFailureCode, EntitlementContext, EntitlementVerifier};
use crate::negotiation::{Negotiated, Offer, TranscriptBinding, Verification, Version};
use crate::types::Clock;

impl Session {
    /// The adapter must verify the expected exit identity and handshake freshness.
    pub fn authenticate_channel(&mut self, verification: Verification) -> Result<(), Error> {
        self.expect_state(State::AwaitingChannel)?;
        if verification == Verification::Rejected {
            return self.fail(Error::UnauthenticatedChannel);
        }
        self.state = State::AwaitingNegotiation;
        Ok(())
    }

    /// Select the highest common version at or above the signed manifest minimum.
    pub fn negotiate(
        &mut self,
        local: &Offer,
        peer: &Offer,
        minimum: Version,
        binding: TranscriptBinding,
    ) -> Result<&Negotiated, Error> {
        self.expect_state(State::AwaitingNegotiation)?;
        if binding.local != binding.peer {
            return self.fail(Error::UnboundNegotiation);
        }
        let version = local
            .versions
            .intersection(&peer.versions)
            .copied()
            .filter(|version| *version >= minimum)
            .max();
        let Some(version) = version else {
            return self.fail(Error::UnsupportedVersion);
        };
        let capabilities = local
            .capabilities
            .intersection(&peer.capabilities)
            .cloned()
            .collect();
        self.negotiated = Some(Negotiated {
            version,
            capabilities,
            transcript_binding: binding.local,
        });
        self.state = State::AwaitingEntitlement;
        Ok(self.negotiated.as_ref().expect("negotiation just stored"))
    }

    /// Verify entitlement using adapter-owned signature and replay state.
    ///
    /// A rejection closes the session and preserves its coarse code in the
    /// returned error; the adapter may send the matching `AUTH_FAILED` frame.
    pub fn authorize(
        &mut self,
        verifier: &mut impl EntitlementVerifier,
        certificate: &[u8],
        clock: &impl Clock,
    ) -> Result<(), Error> {
        self.expect_state(State::AwaitingEntitlement)?;
        let (Some(pool_id), Some(session_id)) = (self.pool_id, self.id) else {
            return self.fail(Error::AuthorizationFailed(AuthFailureCode::Invalid));
        };
        let now = clock.now();
        let context = EntitlementContext {
            pool_id,
            session_id,
            now,
        };
        if let Err(code) = verifier.verify(certificate, context) {
            return self.fail(Error::AuthorizationFailed(code));
        }
        self.state = State::Active;
        self.suspended_at = None;
        self.timers = Some(TimerState {
            last_received: now,
            last_sent_keepalive: now,
            last_rekey: now,
            drain_deadline: None,
        });
        Ok(())
    }
}
