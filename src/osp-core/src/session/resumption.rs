//! Session closure, suspension, and ticket-verified resumption.
//!
//! `ResumptionTicket` resumes a `Session`; RM0 clears streams and datagrams,
//! while `rm1` can preserve bounded stream recovery state.

use super::{Error, Session, State, TimerState};
use crate::auth::{AuthFailureCode, ResumptionTicket, ResumptionVerifier};
use crate::types::Clock;
#[cfg(feature = "rm1")]
use crate::{config::RecoveryMode, frame::Frame, types::StreamId};

impl Session {
    pub fn close(&mut self) {
        self.state = State::Closed;
        self.negotiated = None;
        self.streams.clear();
        self.datagrams.clear();
        self.timers = None;
        self.suspended_at = None;
    }

    /// Close a session when an adapter detects a failure, including expiry.
    pub fn abort(&mut self) {
        self.close();
    }

    /// Suspend a live session after its cover connection is lost.
    pub fn suspend(&mut self, clock: &impl Clock) -> Result<(), Error> {
        if !matches!(self.state, State::Active | State::Draining) {
            return self.fail(Error::InvalidState);
        }
        self.state = State::Suspended;
        self.timers = None;
        self.suspended_at = Some(clock.now());
        Ok(())
    }

    /// Resume the same session using an adapter-authenticated, single-use ticket.
    ///
    /// RM0 clears every stream and datagram. With the `rm1` feature and RM1
    /// configured, streams retain bounded offsets and buffers; datagrams reset.
    pub fn resume(
        &mut self,
        ticket: &ResumptionTicket,
        verifier: &mut impl ResumptionVerifier,
        clock: &impl Clock,
    ) -> Result<(), Error> {
        if self.state != State::Suspended {
            return self.fail(Error::InvalidState);
        }
        let now = clock.now();
        let (Some(session_id), Some(pool_id)) = (self.id, self.pool_id) else {
            return self.fail(Error::ResumeRejected(AuthFailureCode::Invalid));
        };
        if ticket.session_id != session_id {
            return self.fail(Error::ResumeRejected(AuthFailureCode::Invalid));
        }
        if ticket.pool_id != pool_id {
            return self.fail(Error::ResumeRejected(AuthFailureCode::WrongPool));
        }
        if now >= ticket.expires_at {
            return self.fail(Error::ResumeRejected(AuthFailureCode::Expired));
        }
        #[cfg(feature = "rm1")]
        if self.config.recovery_mode == RecoveryMode::Rm1
            && self.suspended_at.is_some_and(|suspended_at| {
                now.elapsed_since(suspended_at) >= self.config.rm1_hold_timeout
            })
        {
            return self.fail(Error::ResumeRejected(AuthFailureCode::Expired));
        }
        if let Err(code) = verifier.verify(ticket, now) {
            return self.fail(Error::ResumeRejected(code));
        }
        self.datagrams.clear();
        #[cfg(not(feature = "rm1"))]
        self.streams.clear();
        #[cfg(feature = "rm1")]
        if self.config.recovery_mode == RecoveryMode::Rm0 {
            self.streams.clear();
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

    #[cfg(feature = "rm1")]
    pub fn acknowledge_stream(&mut self, stream_id: StreamId) -> Result<Frame, Error> {
        self.expect_active()?;
        let Some(stream) = self.streams.get(&stream_id) else {
            return Err(Error::UnknownStream);
        };
        Ok(Frame::StreamAck {
            stream_id,
            offset: stream.receive_offset,
        })
    }

    #[cfg(feature = "rm1")]
    pub fn pending_retransmissions(&mut self, stream_id: StreamId) -> Result<Vec<Frame>, Error> {
        self.expect_active()?;
        if self.config.recovery_mode != RecoveryMode::Rm1 {
            return Err(Error::InvalidState);
        }
        let Some(stream) = self.streams.get(&stream_id) else {
            return Err(Error::UnknownStream);
        };
        Ok(stream
            .retransmit
            .iter()
            .filter_map(|(offset, data)| {
                let end = offset.saturating_add(data.len() as u64);
                if end <= stream.acknowledged_offset {
                    return None;
                }
                let trim = stream.acknowledged_offset.saturating_sub(*offset) as usize;
                Some(Frame::StreamData {
                    stream_id,
                    data: data[trim..].to_vec(),
                    offset: offset.saturating_add(trim as u64),
                })
            })
            .collect())
    }

    #[cfg(feature = "rm1")]
    pub fn receive_stream_ack(&mut self, stream_id: StreamId, offset: u64) -> Result<(), Error> {
        self.expect_active()?;
        let Some(stream) = self.streams.get_mut(&stream_id) else {
            return self.fail(Error::UnknownStream);
        };
        if offset < stream.acknowledged_offset || offset > stream.send_offset {
            return self.fail(Error::InvalidFrame);
        }
        stream.acknowledged_offset = offset;
        while let Some((chunk_offset, data)) = stream.retransmit.front() {
            let end = chunk_offset.saturating_add(data.len() as u64);
            if end > offset {
                break;
            }
            let (_, data) = stream.retransmit.pop_front().expect("front was present");
            stream.retransmit_bytes -= data.len();
        }
        Ok(())
    }
}
