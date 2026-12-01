//! Stream lifecycle, ordered data, and `CreditScope` flow control by `StreamId`.
//!
//! With `rm1`, this module also assigns byte offsets and accounts for bounded
//! retransmission data and acknowledgements.

use super::{Error, Session, StreamState};
#[cfg(feature = "rm1")]
use crate::config::RecoveryMode;
use crate::frame::{CreditScope, Frame};
use crate::types::{StreamId, Target};

impl Session {
    pub fn open_stream(&mut self, stream_id: StreamId, target: Target) -> Result<Frame, Error> {
        self.expect_active()?;
        if self.streams.contains_key(&stream_id) {
            return self.fail(Error::InvalidFrame);
        }
        self.streams.insert(
            stream_id,
            StreamState::new(target.clone(), self.config.stream_credit),
        );
        Ok(Frame::OpenStream { stream_id, target })
    }

    pub fn receive_stream_open(
        &mut self,
        stream_id: StreamId,
        target: Target,
    ) -> Result<(), Error> {
        self.expect_active()?;
        if self.streams.contains_key(&stream_id) {
            return self.fail(Error::InvalidFrame);
        }
        self.streams.insert(
            stream_id,
            StreamState::new(target, self.config.stream_credit),
        );
        Ok(())
    }

    pub fn stream_target(&self, stream_id: StreamId) -> Option<&Target> {
        self.streams.get(&stream_id).map(|stream| &stream.target)
    }

    pub fn send_stream_data(&mut self, stream_id: StreamId, data: Vec<u8>) -> Result<Frame, Error> {
        self.expect_active_or_draining()?;
        let Some(stream) = self.streams.get_mut(&stream_id) else {
            return Err(Error::UnknownStream);
        };
        if stream.send_closed {
            return Err(Error::StreamClosed);
        }
        let amount = data.len() as u64;
        if amount > self.send_session_credit || amount > stream.send_credit {
            return Err(Error::InsufficientCredit);
        }
        #[cfg(feature = "rm1")]
        let offset = if self.config.recovery_mode == RecoveryMode::Rm1 {
            if stream.retransmit_bytes.saturating_add(data.len()) > self.config.max_retransmit_bytes
            {
                return Err(Error::RecoveryBufferFull);
            }
            let offset = stream.send_offset;
            let Some(next_offset) = stream.send_offset.checked_add(amount) else {
                return self.fail(Error::InvalidFrame);
            };
            stream.send_offset = next_offset;
            stream.retransmit_bytes += data.len();
            stream.retransmit.push_back((offset, data.clone()));
            offset
        } else {
            0
        };
        self.send_session_credit -= amount;
        stream.send_credit -= amount;
        Ok(Frame::StreamData {
            stream_id,
            data,
            #[cfg(feature = "rm1")]
            offset,
        })
    }
    pub fn receive_stream_data(
        &mut self,
        stream_id: StreamId,
        data: &[u8],
        #[cfg(feature = "rm1")] offset: u64,
    ) -> Result<bool, Error> {
        self.expect_active_or_draining()?;
        let Some(stream) = self.streams.get_mut(&stream_id) else {
            return self.fail(Error::UnknownStream);
        };
        if stream.receive_closed {
            return self.fail(Error::InvalidFrame);
        }
        #[cfg(feature = "rm1")]
        if self.config.recovery_mode == RecoveryMode::Rm1 {
            let Some(end) = offset.checked_add(data.len() as u64) else {
                return self.fail(Error::InvalidFrame);
            };
            if end <= stream.receive_offset {
                return Ok(false);
            }
            if offset != stream.receive_offset {
                return self.fail(Error::InvalidFrame);
            }
            stream.receive_offset = end;
        }
        let amount = data.len() as u64;
        if amount > self.receive_session_credit || amount > stream.receive_credit {
            return self.fail(Error::InvalidFrame);
        }
        self.receive_session_credit -= amount;
        stream.receive_credit -= amount;
        Ok(true)
    }

    pub fn finish_stream(&mut self, stream_id: StreamId) -> Result<Frame, Error> {
        self.expect_active_or_draining()?;
        let Some(stream) = self.streams.get_mut(&stream_id) else {
            return Err(Error::UnknownStream);
        };
        if stream.send_closed {
            return Err(Error::StreamClosed);
        }
        stream.send_closed = true;
        self.remove_finished_stream(stream_id);
        Ok(Frame::StreamFinish { stream_id })
    }

    pub fn receive_stream_finish(&mut self, stream_id: StreamId) -> Result<(), Error> {
        self.expect_active_or_draining()?;
        let Some(stream) = self.streams.get_mut(&stream_id) else {
            return self.fail(Error::UnknownStream);
        };
        if stream.receive_closed {
            return self.fail(Error::InvalidFrame);
        }
        stream.receive_closed = true;
        self.remove_finished_stream(stream_id);
        Ok(())
    }

    pub fn close_stream(&mut self, stream_id: StreamId) -> Result<Frame, Error> {
        self.expect_active_or_draining()?;
        if self.streams.remove(&stream_id).is_none() {
            return Err(Error::UnknownStream);
        }
        Ok(Frame::CloseStream { stream_id })
    }

    pub fn reset_stream(&mut self, stream_id: StreamId, code: u64) -> Result<Frame, Error> {
        self.expect_active_or_draining()?;
        if self.streams.remove(&stream_id).is_none() {
            return Err(Error::UnknownStream);
        }
        Ok(Frame::ResetStream { stream_id, code })
    }

    pub fn receive_stream_reset(&mut self, stream_id: StreamId) -> Result<(), Error> {
        self.expect_active_or_draining()?;
        if self.streams.remove(&stream_id).is_none() {
            return self.fail(Error::UnknownStream);
        }
        Ok(())
    }

    pub fn receive_stream_close(&mut self, stream_id: StreamId) -> Result<(), Error> {
        self.expect_active_or_draining()?;
        if self.streams.remove(&stream_id).is_none() {
            return self.fail(Error::UnknownStream);
        }
        Ok(())
    }

    pub fn grant_credit(&mut self, scope: CreditScope, amount: u64) -> Result<Frame, Error> {
        self.expect_active_or_draining()?;
        if amount == 0 {
            return self.fail(Error::InvalidFrame);
        }
        match scope {
            CreditScope::Session => {
                let Some(credit) = self.receive_session_credit.checked_add(amount) else {
                    return self.fail(Error::CreditOverflow);
                };
                self.receive_session_credit = credit;
            }
            CreditScope::Stream(stream_id) => {
                let Some(current_credit) = self
                    .streams
                    .get(&stream_id)
                    .map(|stream| stream.receive_credit)
                else {
                    return Err(Error::UnknownStream);
                };
                let Some(credit) = current_credit.checked_add(amount) else {
                    return self.fail(Error::CreditOverflow);
                };
                self.streams
                    .get_mut(&stream_id)
                    .expect("stream was just checked")
                    .receive_credit = credit;
            }
        }
        Ok(Frame::Credit { scope, amount })
    }

    pub fn receive_credit(&mut self, scope: CreditScope, amount: u64) -> Result<(), Error> {
        self.expect_active_or_draining()?;
        if amount == 0 {
            return self.fail(Error::InvalidFrame);
        }
        match scope {
            CreditScope::Session => {
                let Some(credit) = self.send_session_credit.checked_add(amount) else {
                    return self.fail(Error::CreditOverflow);
                };
                self.send_session_credit = credit;
            }
            CreditScope::Stream(stream_id) => {
                let Some(stream) = self.streams.get_mut(&stream_id) else {
                    return self.fail(Error::UnknownStream);
                };
                let Some(credit) = stream.send_credit.checked_add(amount) else {
                    return self.fail(Error::CreditOverflow);
                };
                stream.send_credit = credit;
            }
        }
        Ok(())
    }
}
