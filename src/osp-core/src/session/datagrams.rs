//! Datagram association lifecycle, size checks, and session-credit accounting.
//!
//! `Session` owns the flow set; `FlowId` and `Frame` identify associations and
//! their open, send, close, and reset operations.

use super::{Error, Session};
use crate::frame::Frame;
use crate::types::FlowId;

impl Session {
    pub fn open_datagram(&mut self, flow_id: FlowId) -> Result<Frame, Error> {
        self.expect_active()?;
        if !self.datagrams.insert(flow_id) {
            return self.fail(Error::InvalidFrame);
        }
        Ok(Frame::OpenDatagram { flow_id })
    }

    pub fn receive_datagram_open(&mut self, flow_id: FlowId) -> Result<(), Error> {
        self.expect_active()?;
        if !self.datagrams.insert(flow_id) {
            return self.fail(Error::InvalidFrame);
        }
        Ok(())
    }

    pub fn send_datagram(&mut self, flow_id: FlowId, data: Vec<u8>) -> Result<Frame, Error> {
        self.expect_active_or_draining()?;
        if !self.datagrams.contains(&flow_id) {
            return Err(Error::UnknownFlow);
        }
        if data.len() > self.max_datagram_size {
            return Err(Error::DatagramTooLarge);
        }
        let amount = data.len() as u64;
        if amount > self.send_session_credit {
            return Err(Error::InsufficientCredit);
        }
        self.send_session_credit -= amount;
        Ok(Frame::Datagram { flow_id, data })
    }

    pub fn receive_datagram(&mut self, flow_id: FlowId, data: &[u8]) -> Result<(), Error> {
        self.expect_active_or_draining()?;
        if !self.datagrams.contains(&flow_id) {
            return self.fail(Error::InvalidFrame);
        }
        if data.len() > self.max_datagram_size {
            return self.fail(Error::InvalidFrame);
        }
        let amount = data.len() as u64;
        if amount > self.receive_session_credit {
            return self.fail(Error::InvalidFrame);
        }
        self.receive_session_credit -= amount;
        Ok(())
    }

    pub fn close_datagram(&mut self, flow_id: FlowId) -> Result<Frame, Error> {
        self.expect_active_or_draining()?;
        if !self.datagrams.remove(&flow_id) {
            return Err(Error::UnknownFlow);
        }
        Ok(Frame::CloseDatagram { flow_id })
    }

    pub fn receive_datagram_close(&mut self, flow_id: FlowId) -> Result<(), Error> {
        self.expect_active_or_draining()?;
        if !self.datagrams.remove(&flow_id) {
            return self.fail(Error::UnknownFlow);
        }
        Ok(())
    }

    pub fn reset_datagram(&mut self, flow_id: FlowId, code: u64) -> Result<Frame, Error> {
        self.expect_active_or_draining()?;
        if !self.datagrams.remove(&flow_id) {
            return Err(Error::UnknownFlow);
        }
        Ok(Frame::ResetDatagram { flow_id, code })
    }

    pub fn receive_datagram_reset(&mut self, flow_id: FlowId) -> Result<(), Error> {
        self.expect_active_or_draining()?;
        if !self.datagrams.remove(&flow_id) {
            return self.fail(Error::UnknownFlow);
        }
        Ok(())
    }
}
