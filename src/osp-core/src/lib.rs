//! Transport-independent OSP negotiation, logical frames, and session lifecycle.
//!
//! This crate does not authenticate peers or verify entitlements. Adapters must
//! supply verified results, including the binding of negotiation to the secure
//! channel transcript. These types do not define a wire representation.

use std::collections::BTreeSet;
use std::net::IpAddr;

/// A 128-bit session identifier supplied by the secure-channel adapter.
///
/// The adapter must generate it randomly inside the secure channel and bind
/// the session to the exit and entitlement keys.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SessionId(pub [u8; 16]);

/// A logical stream identifier, scoped to a session.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct StreamId(pub u64);

/// A logical UDP association identifier, scoped to a session.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct FlowId(pub u64);

/// A stream target. Hostnames are resolved by the exit, not the client.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Target {
    Hostname { hostname: String, port: u16 },
    Ip { address: IpAddr, port: u16 },
}

/// A logical OSP frame; it does not prescribe transport packet boundaries.
///
/// Streams survive a transport change only if RM1 is implemented; datagram
/// flows never survive one. These types do not implement recovery.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Frame {
    OpenStream {
        stream_id: StreamId,
        target: Target,
    },
    StreamData {
        stream_id: StreamId,
        data: Vec<u8>,
    },
    /// Finish sending on one direction of a bidirectional stream.
    StreamFinish {
        stream_id: StreamId,
    },
    Datagram {
        flow_id: FlowId,
        data: Vec<u8>,
    },
    /// Grant credit for a stream or the whole session.
    Credit {
        scope: CreditScope,
        amount: u64,
    },
    Control(Control),
    /// An unrecognized extension must be ignored by the receiving adapter.
    Extension {
        identifier: u64,
        data: Vec<u8>,
    },
}

/// The scope of a flow-control credit grant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CreditScope {
    Session,
    Stream(StreamId),
}

/// Logical control messages, without a prescribed wire format.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Control {
    Ping,
    Padding {
        length: usize,
    },
    PathProbe,
    Drain,
    Rekey,
    /// Deliver an entitlement certificate for a payment already made, never a payment request.
    RenewEntitlement {
        certificate: Vec<u8>,
    },
    /// Opaque manifest update; its format and verification are outside this crate.
    ManifestDelta {
        delta: Vec<u8>,
    },
    /// Opaque transport hint; it cannot authorize a downgrade.
    TransportHint {
        hint: Vec<u8>,
    },
    VersionUnsupported {
        supported: BTreeSet<Version>,
    },
    /// Coarse authentication failure code; its taxonomy is not yet specified.
    AuthFailed {
        coarse_code: String,
    },
}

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

    #[test]
    fn session_ids_preserve_all_128_bits_and_distinguish_sessions() {
        let bytes = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 255];
        let id = SessionId(bytes);
        let mut other = bytes;
        other[15] = 254;
        assert_eq!(id.0, bytes);
        assert_ne!(id, SessionId(other));
    }

    #[test]
    fn logical_frames_preserve_targets_flow_scope_and_payloads() {
        let hostname = Frame::OpenStream {
            stream_id: StreamId(1),
            target: Target::Hostname {
                hostname: "example.test".into(),
                port: 443,
            },
        };
        let ip = Frame::OpenStream {
            stream_id: StreamId(1),
            target: Target::Ip {
                address: "2001:db8::1".parse().unwrap(),
                port: 443,
            },
        };
        assert_ne!(hostname, ip);

        let datagram = Frame::Datagram {
            flow_id: FlowId(7),
            data: vec![0, 255, 1],
        };
        assert!(matches!(
            datagram,
            Frame::Datagram { flow_id: FlowId(7), data } if data == [0, 255, 1]
        ));
        assert_ne!(
            Frame::Credit {
                scope: CreditScope::Session,
                amount: 1024,
            },
            Frame::Credit {
                scope: CreditScope::Stream(StreamId(1)),
                amount: 1024,
            }
        );
    }

    #[test]
    fn failure_and_renewal_controls_preserve_their_contents() {
        let versions = [Version(1), Version(3)].into_iter().collect();
        let unsupported = Frame::Control(Control::VersionUnsupported {
            supported: versions,
        });
        assert!(matches!(
            unsupported,
            Frame::Control(Control::VersionUnsupported { supported })
                if supported == [Version(1), Version(3)].into_iter().collect()
        ));
        let renewal = Control::RenewEntitlement {
            certificate: vec![0, 255, 42],
        };
        assert!(matches!(
            renewal,
            Control::RenewEntitlement { certificate } if certificate == [0, 255, 42]
        ));
        assert_ne!(
            Control::AuthFailed {
                coarse_code: "invalid".into(),
            },
            Control::VersionUnsupported {
                supported: BTreeSet::new(),
            }
        );
    }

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
