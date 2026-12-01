//! Sliding anti-replay window for per-session packet numbers.
//!
//! `ReplayWindow` accepts reordered in-window numbers once and rejects
//! duplicates or numbers that have fallen outside its 64-packet window.

use crate::types::PacketNumber;

#[derive(Debug, Default)]
pub(super) struct ReplayWindow {
    highest: Option<u64>,
    seen: u64,
}

impl ReplayWindow {
    pub(super) fn accept(&mut self, packet_number: PacketNumber) -> bool {
        let number = packet_number.0;
        match self.highest {
            None => {
                self.highest = Some(number);
                self.seen = 1;
                true
            }
            Some(highest) if number > highest => {
                let shift = number - highest;
                self.seen = if shift >= u64::BITS as u64 {
                    1
                } else {
                    (self.seen << shift) | 1
                };
                self.highest = Some(number);
                true
            }
            Some(highest) => {
                let distance = highest - number;
                if distance >= u64::BITS as u64 {
                    return false;
                }
                let mask = 1u64 << distance;
                if self.seen & mask != 0 {
                    false
                } else {
                    self.seen |= mask;
                    true
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ReplayWindow;
    use crate::PacketNumber;

    #[test]
    fn accepts_reordering_once_and_rejects_stale_packets() {
        let mut window = ReplayWindow::default();
        assert!(window.accept(PacketNumber(100)));
        assert!(window.accept(PacketNumber(99)));
        assert!(!window.accept(PacketNumber(99)));
        assert!(!window.accept(PacketNumber(36)));
    }
}
