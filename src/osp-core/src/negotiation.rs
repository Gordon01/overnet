//! OSP version and capability negotiation data.
//!
//! `Offer` advertises supported versions and capabilities, while
//! `TranscriptBinding` and `Negotiated` capture the bound result.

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

/// Channel-binding values derived by the adapter from the secure-channel
/// transcript (for example, with a TLS exporter).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TranscriptBinding {
    pub local: [u8; 32],
    pub peer: [u8; 32],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Negotiated {
    pub version: Version,
    pub capabilities: BTreeSet<Capability>,
    pub transcript_binding: [u8; 32],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verification {
    Verified,
    Rejected,
}
