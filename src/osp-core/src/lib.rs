//! Transport-independent OSP negotiation and session lifecycle.
//!
//! This crate does not authenticate peers or verify entitlements. Adapters must
//! supply verified results, including the binding of negotiation to the secure
//! channel transcript. These types do not define a wire representation.

use std::collections::BTreeSet;

/// An OSP version, independent of transport and secure-channel versions.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Version(pub u16);

/// An opaque capability identifier; unknown identifiers have no effect unless
/// both peers advertise them.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Capability(pub String);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Offer {
    pub versions: BTreeSet<Version>,
    pub capabilities: BTreeSet<Capability>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Negotiated {
    pub version: Version,
    pub capabilities: BTreeSet<Capability>,
}

/// Inputs from the secure-channel adapter, not cryptographic proof.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verification {
    Verified,
    Rejected,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    AwaitingChannel,
    AwaitingNegotiation,
    AwaitingEntitlement,
    Active,
    Draining,
    Closed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidState,
    UnauthenticatedChannel,
    UnboundNegotiation,
    UnsupportedVersion,
    AuthorizationFailed,
}

/// One OSP session. Any protocol error permanently closes this instance.
#[derive(Debug)]
pub struct Session {
    state: State,
    negotiated: Option<Negotiated>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            state: State::AwaitingChannel,
            negotiated: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// The adapter must verify the expected exit identity and handshake freshness.
    pub fn authenticate_channel(&mut self, verification: Verification) -> Result<(), Error> {
        self.expect_state(State::AwaitingChannel)?;
        if verification == Verification::Rejected {
            return self.fail(Error::UnauthenticatedChannel);
        }
        self.state = State::AwaitingNegotiation;
        Ok(())
    }

    /// The minimum must come from an authenticated pool manifest. The adapter
    /// must verify that both offers are bound to this channel's transcript.
    pub fn negotiate(
        &mut self,
        local: &Offer,
        peer: &Offer,
        minimum: Version,
        transcript_binding: Verification,
    ) -> Result<&Negotiated, Error> {
        self.expect_state(State::AwaitingNegotiation)?;
        if transcript_binding == Verification::Rejected {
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
        });
        self.state = State::AwaitingEntitlement;
        Ok(self.negotiated.as_ref().expect("negotiation just stored"))
    }

    /// The entitlement adapter must check validity, expiry, pool and replay.
    pub fn authorize(&mut self, verification: Verification) -> Result<(), Error> {
        self.expect_state(State::AwaitingEntitlement)?;
        if verification == Verification::Rejected {
            return self.fail(Error::AuthorizationFailed);
        }
        self.state = State::Active;
        Ok(())
    }

    pub fn drain(&mut self) -> Result<(), Error> {
        self.expect_state(State::Active)?;
        self.state = State::Draining;
        Ok(())
    }

    pub fn close(&mut self) {
        self.state = State::Closed;
        self.negotiated = None;
    }

    /// Close a session when an adapter detects a failure, including expiry.
    pub fn abort(&mut self) {
        self.close();
    }

    fn expect_state(&mut self, expected: State) -> Result<(), Error> {
        if self.state != expected {
            return self.fail(Error::InvalidState);
        }
        Ok(())
    }

    fn fail<T>(&mut self, error: Error) -> Result<T, Error> {
        self.close();
        Err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(versions: &[u16], capabilities: &[&str]) -> Offer {
        Offer {
            versions: versions.iter().copied().map(Version).collect(),
            capabilities: capabilities
                .iter()
                .map(|name| Capability((*name).to_owned()))
                .collect(),
        }
    }

    fn authenticated() -> Session {
        let mut session = Session::new();
        session
            .authenticate_channel(Verification::Verified)
            .unwrap();
        session
    }

    #[test]
    fn negotiates_highest_mutual_version_and_capabilities() {
        let mut session = authenticated();
        let selected = session
            .negotiate(
                &offer(&[1, 2, 4], &["padding", "local"]),
                &offer(&[2, 3, 4], &["padding", "unknown"]),
                Version(2),
                Verification::Verified,
            )
            .unwrap();
        assert_eq!(selected.version, Version(4));
        assert_eq!(selected.capabilities, offer(&[], &["padding"]).capabilities);
        assert_eq!(session.state(), State::AwaitingEntitlement);
        session.authorize(Verification::Verified).unwrap();
        assert_eq!(session.state(), State::Active);
        session.drain().unwrap();
        assert_eq!(session.state(), State::Draining);
        session.close();
        assert_eq!(session.state(), State::Closed);
    }

    #[test]
    fn rejects_downgrade_and_incompatible_versions() {
        for (local, peer, minimum) in [
            (offer(&[1, 2], &[]), offer(&[1], &[]), Version(2)),
            (offer(&[1], &[]), offer(&[2], &[]), Version(1)),
            (offer(&[], &[]), offer(&[1], &[]), Version(1)),
        ] {
            let mut session = authenticated();
            assert_eq!(
                session.negotiate(&local, &peer, minimum, Verification::Verified),
                Err(Error::UnsupportedVersion)
            );
            assert_eq!(session.state(), State::Closed);
            assert_eq!(
                session.authenticate_channel(Verification::Verified),
                Err(Error::InvalidState)
            );
        }
    }

    #[test]
    fn invalid_order_fails_closed() {
        let mut session = Session::new();
        assert_eq!(
            session.authorize(Verification::Verified),
            Err(Error::InvalidState)
        );
        assert_eq!(session.state(), State::Closed);
        assert_eq!(
            session.authenticate_channel(Verification::Verified),
            Err(Error::InvalidState)
        );
    }

    #[test]
    fn rejected_channel_and_binding_fail_closed() {
        let mut session = Session::new();
        assert_eq!(
            session.authenticate_channel(Verification::Rejected),
            Err(Error::UnauthenticatedChannel)
        );
        assert_eq!(session.state(), State::Closed);

        let mut session = authenticated();
        assert_eq!(
            session.negotiate(
                &offer(&[1], &[]),
                &offer(&[1], &[]),
                Version(1),
                Verification::Rejected
            ),
            Err(Error::UnboundNegotiation)
        );
        assert_eq!(session.state(), State::Closed);
    }

    #[test]
    fn rejected_entitlement_and_adapter_abort_fail_closed() {
        let mut session = authenticated();
        session
            .negotiate(
                &offer(&[1], &[]),
                &offer(&[1], &[]),
                Version(1),
                Verification::Verified,
            )
            .unwrap();
        assert_eq!(
            session.authorize(Verification::Rejected),
            Err(Error::AuthorizationFailed)
        );
        assert_eq!(session.state(), State::Closed);
        assert_eq!(session.drain(), Err(Error::InvalidState));

        let mut session = authenticated();
        session.abort();
        assert_eq!(session.state(), State::Closed);
    }
}
