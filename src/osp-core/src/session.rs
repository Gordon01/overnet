//! OSP session state machine and shared state for its protocol operations.
//!
//! `Session` coordinates the lifecycle; `State` and `Error` describe its
//! externally observable state and fail-closed protocol errors.

#[cfg(feature = "rm1")]
use std::collections::VecDeque;
use std::collections::{BTreeMap, BTreeSet};

use crate::auth::AuthFailureCode;
use crate::config::SessionConfig;
use crate::negotiation::Negotiated;
use crate::types::{FlowId, PoolId, SessionId, StreamId, Target, Timestamp};

mod datagrams;
mod handshake;
mod replay;
mod resumption;
mod streams;
mod timers;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    AwaitingChannel,
    AwaitingNegotiation,
    AwaitingEntitlement,
    Active,
    Draining,
    Suspended,
    Closed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    InvalidState,
    UnauthenticatedChannel,
    UnboundNegotiation,
    UnsupportedVersion,
    AuthorizationFailed(AuthFailureCode),
    ResumeRejected(AuthFailureCode),
    InvalidFrame,
    Replay,
    InsufficientCredit,
    CreditOverflow,
    DatagramTooLarge,
    KeepaliveTimeout,
    UnknownStream,
    UnknownFlow,
    StreamClosed,
    RecoveryBufferFull,
}

#[derive(Debug)]
struct StreamState {
    target: Target,
    send_closed: bool,
    receive_closed: bool,
    send_credit: u64,
    receive_credit: u64,
    #[cfg(feature = "rm1")]
    send_offset: u64,
    #[cfg(feature = "rm1")]
    receive_offset: u64,
    #[cfg(feature = "rm1")]
    acknowledged_offset: u64,
    #[cfg(feature = "rm1")]
    retransmit: VecDeque<(u64, Vec<u8>)>,
    #[cfg(feature = "rm1")]
    retransmit_bytes: usize,
}

impl StreamState {
    fn new(target: Target, stream_credit: u64) -> Self {
        Self {
            target,
            send_closed: false,
            receive_closed: false,
            send_credit: stream_credit,
            receive_credit: stream_credit,
            #[cfg(feature = "rm1")]
            send_offset: 0,
            #[cfg(feature = "rm1")]
            receive_offset: 0,
            #[cfg(feature = "rm1")]
            acknowledged_offset: 0,
            #[cfg(feature = "rm1")]
            retransmit: VecDeque::new(),
            #[cfg(feature = "rm1")]
            retransmit_bytes: 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct TimerState {
    last_received: Timestamp,
    last_sent_keepalive: Timestamp,
    last_rekey: Timestamp,
    drain_deadline: Option<Timestamp>,
}

/// One OSP session. Any protocol error permanently closes this instance.
#[derive(Debug)]
pub struct Session {
    state: State,
    id: Option<SessionId>,
    pool_id: Option<PoolId>,
    negotiated: Option<Negotiated>,
    config: SessionConfig,
    streams: BTreeMap<StreamId, StreamState>,
    datagrams: BTreeSet<FlowId>,
    send_session_credit: u64,
    receive_session_credit: u64,
    max_datagram_size: usize,
    replay_window: replay::ReplayWindow,
    timers: Option<TimerState>,
    suspended_at: Option<Timestamp>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// Create a session before its identity and pool are supplied by the adapter.
    pub fn new() -> Self {
        Self::with_config(None, None, SessionConfig::default())
    }

    /// Create a session with its adapter-generated identity and expected pool.
    pub fn with_context(session_id: SessionId, pool_id: PoolId, config: SessionConfig) -> Self {
        Self::with_config(Some(session_id), Some(pool_id), config)
    }

    fn with_config(id: Option<SessionId>, pool_id: Option<PoolId>, config: SessionConfig) -> Self {
        Self {
            state: State::AwaitingChannel,
            id,
            pool_id,
            negotiated: None,
            send_session_credit: config.session_credit,
            receive_session_credit: config.session_credit,
            max_datagram_size: config.max_datagram_size,
            config,
            streams: BTreeMap::new(),
            datagrams: BTreeSet::new(),
            replay_window: replay::ReplayWindow::default(),
            timers: None,
            suspended_at: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn session_id(&self) -> Option<SessionId> {
        self.id
    }

    /// Bind adapter-generated session and pool identifiers before channel setup.
    pub fn set_context(&mut self, session_id: SessionId, pool_id: PoolId) -> Result<(), Error> {
        self.expect_state(State::AwaitingChannel)?;
        if self.id.is_some() || self.pool_id.is_some() {
            return self.fail(Error::InvalidState);
        }
        self.id = Some(session_id);
        self.pool_id = Some(pool_id);
        Ok(())
    }

    pub fn negotiated(&self) -> Option<&Negotiated> {
        self.negotiated.as_ref()
    }

    fn remove_finished_stream(&mut self, stream_id: StreamId) {
        if self
            .streams
            .get(&stream_id)
            .is_some_and(|stream| stream.send_closed && stream.receive_closed)
        {
            self.streams.remove(&stream_id);
        }
    }

    fn expect_active(&mut self) -> Result<(), Error> {
        if self.state != State::Active {
            return self.fail(Error::InvalidState);
        }
        Ok(())
    }

    fn expect_active_or_draining(&mut self) -> Result<(), Error> {
        if !matches!(self.state, State::Active | State::Draining) {
            return self.fail(Error::InvalidState);
        }
        Ok(())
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
