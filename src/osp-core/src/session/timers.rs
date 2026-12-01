//! Keepalive, rekey, drain, and packet-observation timer operations.
//!
//! `Session::tick` uses the caller's `Clock` and returns `Control` frames for
//! the adapter to send.

use super::{Error, Session, State};
use crate::frame::{Control, Frame};
use crate::types::{Clock, PacketNumber};

impl Session {
    /// Begin graceful drain and return the control frame to send.
    pub fn begin_drain(&mut self, clock: &impl Clock) -> Result<Frame, Error> {
        self.expect_state(State::Active)?;
        let deadline = clock.now().after(self.config.drain_timeout);
        let Some(timers) = self.timers.as_mut() else {
            return self.fail(Error::InvalidState);
        };
        timers.drain_deadline = Some(deadline);
        self.state = State::Draining;
        Ok(Frame::Control(Control::Drain))
    }

    /// Advance timers without consulting wall time or performing I/O.
    pub fn tick(&mut self, clock: &impl Clock) -> Result<Vec<Frame>, Error> {
        if !matches!(self.state, State::Active | State::Draining) {
            return self.fail(Error::InvalidState);
        }
        let now = clock.now();
        let Some(timers) = self.timers.as_mut() else {
            return self.fail(Error::InvalidState);
        };
        if self.state == State::Draining
            && timers
                .drain_deadline
                .is_some_and(|deadline| now >= deadline)
        {
            self.close();
            return Ok(Vec::new());
        }
        if now.elapsed_since(timers.last_received) >= self.config.keepalive_timeout {
            return self.fail(Error::KeepaliveTimeout);
        }

        let mut frames = Vec::new();
        if now.elapsed_since(timers.last_sent_keepalive) >= self.config.keepalive_interval {
            frames.push(Frame::Control(Control::Ping));
            timers.last_sent_keepalive = now;
        }
        if now.elapsed_since(timers.last_rekey) >= self.config.rekey_interval {
            frames.push(Frame::Control(Control::Rekey));
            timers.last_rekey = now;
        }
        Ok(frames)
    }

    /// Record a packet number before processing its frame; duplicates and stale
    /// packets fail closed. Packet numbers are scoped to this session.
    pub fn observe_packet(
        &mut self,
        packet_number: PacketNumber,
        clock: &impl Clock,
    ) -> Result<(), Error> {
        if !matches!(self.state, State::Active | State::Draining) {
            return self.fail(Error::InvalidState);
        }
        if !self.replay_window.accept(packet_number) {
            return self.fail(Error::Replay);
        }
        if let Some(timers) = self.timers.as_mut() {
            timers.last_received = clock.now();
        }
        Ok(())
    }

    /// Update the path's maximum datagram size, capped by the session policy.
    pub fn set_path_datagram_limit(&mut self, path_limit: usize) -> Result<(), Error> {
        self.expect_active()?;
        self.max_datagram_size = path_limit.min(self.config.max_datagram_size);
        Ok(())
    }
}
