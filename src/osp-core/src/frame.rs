//! Logical OSP messages, independent of wire encoding and packet boundaries.
//!
//! `Frame` covers stream and datagram events, `CreditScope` grants, and
//! `Control` messages; adapters define how these values are serialized.

use std::collections::BTreeSet;

use crate::auth::AuthFailureCode;
use crate::negotiation::Version;
use crate::types::{FlowId, StreamId, Target};

/// A logical OSP frame, independent of transport packet boundaries.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Frame {
    OpenStream {
        stream_id: StreamId,
        target: Target,
    },
    StreamData {
        stream_id: StreamId,
        data: Vec<u8>,
        #[cfg(feature = "rm1")]
        offset: u64,
    },
    StreamFinish {
        stream_id: StreamId,
    },
    CloseStream {
        stream_id: StreamId,
    },
    ResetStream {
        stream_id: StreamId,
        code: u64,
    },
    OpenDatagram {
        flow_id: FlowId,
    },
    Datagram {
        flow_id: FlowId,
        data: Vec<u8>,
    },
    CloseDatagram {
        flow_id: FlowId,
    },
    ResetDatagram {
        flow_id: FlowId,
        code: u64,
    },
    /// Grant credit for a stream or the whole session.
    Credit {
        scope: CreditScope,
        amount: u64,
    },
    #[cfg(feature = "rm1")]
    StreamAck {
        stream_id: StreamId,
        offset: u64,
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
    /// Delivers a certificate for a payment already made; it never triggers payment.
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
    AuthFailed {
        coarse_code: AuthFailureCode,
    },
}
