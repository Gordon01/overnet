//! Session behavior tests using deterministic clocks and adapter verifiers.
//!
//! These cases cover negotiation, authorization, flow control, replay, and
//! recovery without requiring a transport or cryptographic implementation.

use crate::*;
use std::time::Duration;

#[derive(Clone, Copy)]
struct TestClock(Timestamp);

impl Clock for TestClock {
    fn now(&self) -> Timestamp {
        self.0
    }
}

struct AllowEntitlement;

impl EntitlementVerifier for AllowEntitlement {
    fn verify(
        &mut self,
        _certificate: &[u8],
        _context: EntitlementContext,
    ) -> Result<(), AuthFailureCode> {
        Ok(())
    }
}

struct AllowResume;

impl ResumptionVerifier for AllowResume {
    fn verify(
        &mut self,
        _ticket: &ResumptionTicket,
        _now: Timestamp,
    ) -> Result<(), AuthFailureCode> {
        Ok(())
    }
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

fn active(config: SessionConfig) -> Session {
    let mut session = Session::with_context(SessionId([1; 16]), PoolId([2; 32]), config);
    session
        .authenticate_channel(Verification::Verified)
        .unwrap();
    session
        .negotiate(
            &offer(&[1, 2, 4], &["padding", "local"]),
            &offer(&[2, 3, 4], &["padding", "unknown"]),
            Version(2),
            TranscriptBinding {
                local: [3; 32],
                peer: [3; 32],
            },
        )
        .unwrap();
    session
        .authorize(
            &mut AllowEntitlement,
            b"cert",
            &TestClock(Timestamp::default()),
        )
        .unwrap();
    session
}

fn target() -> Target {
    Target::Hostname {
        hostname: "example.test".into(),
        port: 443,
    }
}

#[test]
fn negotiation_binds_transcript_and_refuses_downgrade() {
    let mut session = Session::new();
    session
        .authenticate_channel(Verification::Verified)
        .unwrap();
    let selected = session
        .negotiate(
            &offer(&[1, 2, 4], &["padding", "local"]),
            &offer(&[2, 3, 4], &["padding", "unknown"]),
            Version(2),
            TranscriptBinding {
                local: [7; 32],
                peer: [7; 32],
            },
        )
        .unwrap();
    assert_eq!(selected.version, Version(4));
    assert_eq!(selected.transcript_binding, [7; 32]);
    assert_eq!(selected.capabilities, offer(&[], &["padding"]).capabilities);

    let mut session = Session::new();
    session
        .authenticate_channel(Verification::Verified)
        .unwrap();
    assert_eq!(
        session.negotiate(
            &offer(&[1], &[]),
            &offer(&[1], &[]),
            Version(1),
            TranscriptBinding {
                local: [1; 32],
                peer: [2; 32],
            },
        ),
        Err(Error::UnboundNegotiation)
    );
    assert_eq!(session.state(), State::Closed);
}

#[test]
fn no_downgrade_property_holds_for_version_and_minimum_combinations() {
    for minimum in 0..=5 {
        for local_version in 0..=5 {
            for peer_version in 0..=5 {
                let mut session = Session::new();
                session
                    .authenticate_channel(Verification::Verified)
                    .unwrap();
                let result = session.negotiate(
                    &offer(&[local_version], &[]),
                    &offer(&[peer_version], &[]),
                    Version(minimum),
                    TranscriptBinding {
                        local: [5; 32],
                        peer: [5; 32],
                    },
                );
                if local_version == peer_version && local_version >= minimum {
                    assert_eq!(result.unwrap().version, Version(local_version));
                } else {
                    assert_eq!(result, Err(Error::UnsupportedVersion));
                    assert_eq!(session.state(), State::Closed);
                }
            }
        }
    }
}

#[test]
fn entitlement_rejection_is_coarse_and_fails_closed() {
    struct Reject;
    impl EntitlementVerifier for Reject {
        fn verify(&mut self, _: &[u8], _: EntitlementContext) -> Result<(), AuthFailureCode> {
            Err(AuthFailureCode::Replayed)
        }
    }
    let mut session = Session::with_context(
        SessionId([1; 16]),
        PoolId([2; 32]),
        SessionConfig::default(),
    );
    session
        .authenticate_channel(Verification::Verified)
        .unwrap();
    session
        .negotiate(
            &offer(&[1], &[]),
            &offer(&[1], &[]),
            Version(1),
            TranscriptBinding {
                local: [0; 32],
                peer: [0; 32],
            },
        )
        .unwrap();
    assert_eq!(
        session.authorize(&mut Reject, b"cert", &TestClock(Timestamp::default())),
        Err(Error::AuthorizationFailed(AuthFailureCode::Replayed))
    );
    assert_eq!(session.state(), State::Closed);
}

#[test]
fn stream_lifecycle_and_dual_credit_are_enforced() {
    let config = SessionConfig {
        session_credit: 5,
        stream_credit: 4,
        ..SessionConfig::default()
    };
    let mut session = active(config);
    let id = StreamId(1);
    assert_eq!(
        session.open_stream(id, target()).unwrap(),
        Frame::OpenStream {
            stream_id: id,
            target: target()
        }
    );
    assert!(matches!(
        session.send_stream_data(id, vec![1, 2, 3, 4]),
        Ok(Frame::StreamData { .. })
    ));
    assert_eq!(
        session.send_stream_data(id, vec![5]),
        Err(Error::InsufficientCredit)
    );
    session.receive_credit(CreditScope::Session, 10).unwrap();
    session.receive_credit(CreditScope::Stream(id), 2).unwrap();
    session.send_stream_data(id, vec![5, 6]).unwrap();
    session.finish_stream(id).unwrap();
    assert_eq!(
        session.send_stream_data(id, vec![7]),
        Err(Error::StreamClosed)
    );
    session.receive_stream_finish(id).unwrap();
    assert_eq!(session.stream_target(id), None);
}

#[test]
fn datagrams_obey_association_path_limit_and_never_resurrect() {
    let config = SessionConfig {
        max_datagram_size: 100,
        ..SessionConfig::default()
    };
    let mut session = active(config);
    let flow = FlowId(9);
    session.open_datagram(flow).unwrap();
    session.set_path_datagram_limit(3).unwrap();
    session.send_datagram(flow, vec![1, 2, 3]).unwrap();
    assert_eq!(
        session.send_datagram(flow, vec![1, 2, 3, 4]),
        Err(Error::DatagramTooLarge)
    );
    session.close_datagram(flow).unwrap();
    assert_eq!(
        session.send_datagram(flow, vec![1]),
        Err(Error::UnknownFlow)
    );
}

#[test]
fn rejected_authentication_codes_always_close_without_payment_operations() {
    for code in [
        AuthFailureCode::Invalid,
        AuthFailureCode::Expired,
        AuthFailureCode::WrongPool,
        AuthFailureCode::Replayed,
    ] {
        struct Reject(AuthFailureCode);
        impl EntitlementVerifier for Reject {
            fn verify(&mut self, _: &[u8], _: EntitlementContext) -> Result<(), AuthFailureCode> {
                Err(self.0)
            }
        }

        let mut session = Session::with_context(
            SessionId([1; 16]),
            PoolId([2; 32]),
            SessionConfig::default(),
        );
        session
            .authenticate_channel(Verification::Verified)
            .unwrap();
        session
            .negotiate(
                &offer(&[1], &[]),
                &offer(&[1], &[]),
                Version(1),
                TranscriptBinding {
                    local: [0; 32],
                    peer: [0; 32],
                },
            )
            .unwrap();
        assert_eq!(
            session.authorize(&mut Reject(code), b"cert", &TestClock(Timestamp::default())),
            Err(Error::AuthorizationFailed(code))
        );
        assert_eq!(session.state(), State::Closed);
    }
}

#[test]
fn replay_window_accepts_reordering_once_and_fails_closed() {
    let mut session = active(SessionConfig::default());
    let clock = TestClock(Timestamp::default());
    for number in [10, 12, 11] {
        session
            .observe_packet(PacketNumber(number), &clock)
            .unwrap();
    }
    assert_eq!(
        session.observe_packet(PacketNumber(11), &clock),
        Err(Error::Replay)
    );
    assert_eq!(session.state(), State::Closed);
}

#[test]
fn injected_clock_drives_keepalive_rekey_and_drain() {
    let config = SessionConfig {
        keepalive_interval: Duration::from_secs(5),
        keepalive_timeout: Duration::from_secs(20),
        rekey_interval: Duration::from_secs(10),
        drain_timeout: Duration::from_secs(3),
        ..SessionConfig::default()
    };
    let mut session = active(config);
    assert_eq!(
        session
            .tick(&TestClock(Timestamp::from_millis(5_000)))
            .unwrap(),
        vec![Frame::Control(Control::Ping)]
    );
    assert_eq!(
        session
            .tick(&TestClock(Timestamp::from_millis(15_000)))
            .unwrap(),
        vec![
            Frame::Control(Control::Ping),
            Frame::Control(Control::Rekey)
        ]
    );
    let stream_id = StreamId(1);
    session.open_stream(stream_id, target()).unwrap();
    assert_eq!(
        session.begin_drain(&TestClock(Timestamp::from_millis(15_000))),
        Ok(Frame::Control(Control::Drain))
    );
    assert!(matches!(
        session.send_stream_data(stream_id, vec![1]),
        Ok(Frame::StreamData { .. })
    ));
    session
        .tick(&TestClock(Timestamp::from_millis(18_000)))
        .unwrap();
    assert_eq!(session.state(), State::Closed);
}

#[test]
fn keepalive_timeout_fails_closed() {
    let config = SessionConfig {
        keepalive_timeout: Duration::from_secs(2),
        ..SessionConfig::default()
    };
    let mut session = active(config);
    assert_eq!(
        session.tick(&TestClock(Timestamp::from_millis(2_000))),
        Err(Error::KeepaliveTimeout)
    );
    assert_eq!(session.state(), State::Closed);
}

#[test]
fn rm0_resumption_resets_streams_and_datagrams_without_payment_hooks() {
    let mut session = active(SessionConfig::default());
    let stream = StreamId(1);
    let flow = FlowId(2);
    session.open_stream(stream, target()).unwrap();
    session.open_datagram(flow).unwrap();
    session.suspend(&TestClock(Timestamp::default())).unwrap();
    let ticket = ResumptionTicket {
        session_id: SessionId([1; 16]),
        pool_id: PoolId([2; 32]),
        expires_at: Timestamp::from_millis(10_000),
        opaque: vec![4],
    };
    session
        .resume(
            &ticket,
            &mut AllowResume,
            &TestClock(Timestamp::from_millis(1_000)),
        )
        .unwrap();
    assert_eq!(session.state(), State::Active);
    assert_eq!(session.stream_target(stream), None);
    assert_eq!(
        session.send_datagram(flow, vec![1]),
        Err(Error::UnknownFlow)
    );
}

#[test]
fn resume_does_not_repeat_entitlement_verification_or_create_a_payment() {
    struct CountVerifications(usize);
    impl EntitlementVerifier for CountVerifications {
        fn verify(&mut self, _: &[u8], _: EntitlementContext) -> Result<(), AuthFailureCode> {
            self.0 += 1;
            Ok(())
        }
    }

    let mut session = Session::with_context(
        SessionId([1; 16]),
        PoolId([2; 32]),
        SessionConfig::default(),
    );
    session
        .authenticate_channel(Verification::Verified)
        .unwrap();
    session
        .negotiate(
            &offer(&[1], &[]),
            &offer(&[1], &[]),
            Version(1),
            TranscriptBinding {
                local: [0; 32],
                peer: [0; 32],
            },
        )
        .unwrap();
    let mut entitlement_verifier = CountVerifications(0);
    session
        .authorize(
            &mut entitlement_verifier,
            b"cert",
            &TestClock(Timestamp::default()),
        )
        .unwrap();
    session.suspend(&TestClock(Timestamp::default())).unwrap();
    session
        .resume(
            &ResumptionTicket {
                session_id: SessionId([1; 16]),
                pool_id: PoolId([2; 32]),
                expires_at: Timestamp::from_millis(10_000),
                opaque: vec![4],
            },
            &mut AllowResume,
            &TestClock(Timestamp::from_millis(1_000)),
        )
        .unwrap();
    assert_eq!(entitlement_verifier.0, 1);
}

#[test]
fn invalid_order_and_failed_channel_are_closed() {
    let mut session = Session::new();
    assert_eq!(
        session.authenticate_channel(Verification::Rejected),
        Err(Error::UnauthenticatedChannel)
    );
    assert_eq!(session.state(), State::Closed);
    assert_eq!(
        session.authenticate_channel(Verification::Verified),
        Err(Error::InvalidState)
    );
}

#[cfg(feature = "rm1")]
#[test]
fn rm1_recovery_is_bounded_and_acknowledgements_release_memory() {
    let config = SessionConfig {
        recovery_mode: RecoveryMode::Rm1,
        max_retransmit_bytes: 4,
        ..SessionConfig::default()
    };
    let mut session = active(config);
    let id = StreamId(1);
    session.open_stream(id, target()).unwrap();
    let first = session.send_stream_data(id, vec![1, 2]).unwrap();
    let second = session.send_stream_data(id, vec![3, 4]).unwrap();
    assert!(matches!(first, Frame::StreamData { offset: 0, .. }));
    assert!(matches!(second, Frame::StreamData { offset: 2, .. }));
    assert_eq!(
        session.send_stream_data(id, vec![5]),
        Err(Error::RecoveryBufferFull)
    );
    session.receive_stream_ack(id, 2).unwrap();
    session.send_stream_data(id, vec![5, 6]).unwrap();
}

#[cfg(feature = "rm1")]
#[test]
fn rm1_resumption_preserves_stream_buffers_within_hold_time() {
    let config = SessionConfig {
        recovery_mode: RecoveryMode::Rm1,
        ..SessionConfig::default()
    };
    let mut session = active(config);
    let id = StreamId(1);
    session.open_stream(id, target()).unwrap();
    session.send_stream_data(id, vec![1, 2, 3]).unwrap();
    session.suspend(&TestClock(Timestamp::default())).unwrap();
    let ticket = ResumptionTicket {
        session_id: SessionId([1; 16]),
        pool_id: PoolId([2; 32]),
        expires_at: Timestamp::from_millis(60_000),
        opaque: vec![4],
    };
    session
        .resume(
            &ticket,
            &mut AllowResume,
            &TestClock(Timestamp::from_millis(29_000)),
        )
        .unwrap();
    assert_eq!(
        session.pending_retransmissions(id).unwrap(),
        vec![Frame::StreamData {
            stream_id: id,
            data: vec![1, 2, 3],
            offset: 0,
        }]
    );
}

#[cfg(feature = "rm1")]
#[test]
fn rm1_resumption_after_hold_time_fails_closed() {
    let config = SessionConfig {
        recovery_mode: RecoveryMode::Rm1,
        ..SessionConfig::default()
    };
    let mut session = active(config);
    session.suspend(&TestClock(Timestamp::default())).unwrap();
    let ticket = ResumptionTicket {
        session_id: SessionId([1; 16]),
        pool_id: PoolId([2; 32]),
        expires_at: Timestamp::from_millis(60_000),
        opaque: vec![4],
    };
    assert_eq!(
        session.resume(
            &ticket,
            &mut AllowResume,
            &TestClock(Timestamp::from_millis(30_000))
        ),
        Err(Error::ResumeRejected(AuthFailureCode::Expired))
    );
    assert_eq!(session.state(), State::Closed);
}

#[cfg(feature = "rm1")]
#[test]
fn rm1_receive_offsets_ignore_duplicates_and_reject_gaps() {
    let config = SessionConfig {
        recovery_mode: RecoveryMode::Rm1,
        ..SessionConfig::default()
    };
    let mut session = active(config);
    let id = StreamId(1);
    session.receive_stream_open(id, target()).unwrap();
    assert!(session.receive_stream_data(id, &[1, 2], 0).unwrap());
    assert!(!session.receive_stream_data(id, &[1, 2], 0).unwrap());
    assert_eq!(
        session.receive_stream_data(id, &[4], 3),
        Err(Error::InvalidFrame)
    );
    assert_eq!(session.state(), State::Closed);
}
