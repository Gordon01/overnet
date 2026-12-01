//! Strict deterministic CBOR for OSP and signed Rust structures.
//!
//! The profile uses fixed arrays, definite lengths, shortest integer encodings,
//! and no tags or floating-point values. Decoding rejects trailing data and
//! re-encodes the result to verify that the input was canonical.

use std::collections::BTreeSet;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use minicbor::{Decoder, Encoder};

use crate::auth::{AuthFailureCode, EntitlementContext, ResumptionTicket};
use crate::frame::{Control, CreditScope, Frame};
use crate::negotiation::{Capability, Negotiated, Offer, TranscriptBinding, Version};
use crate::types::{FlowId, PoolId, SessionId, StreamId, Target, Timestamp};

/// An error in strict OSP CBOR encoding or decoding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CborError {
    message: String,
}

impl CborError {
    fn message(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for CborError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for CborError {}

fn encode_error(error: impl fmt::Display) -> CborError {
    CborError::message(error.to_string())
}

fn decode_error(error: impl fmt::Display) -> CborError {
    CborError::message(error.to_string())
}

fn array(d: &mut Decoder<'_>, expected: u64) -> Result<(), CborError> {
    match d.array().map_err(decode_error)? {
        Some(actual) if actual == expected => Ok(()),
        Some(_) => Err(CborError::message("unexpected array length")),
        None => Err(CborError::message(
            "indefinite-length arrays are not allowed",
        )),
    }
}

fn check_canonical(input: &[u8], canonical: &[u8]) -> Result<(), CborError> {
    if input != canonical {
        Err(CborError::message(
            "input is not a canonical definite-length CBOR encoding",
        ))
    } else {
        Ok(())
    }
}

fn encode_frame_inner(frame: &Frame, encoder: &mut Encoder<Vec<u8>>) -> Result<(), CborError> {
    match frame {
        Frame::OpenStream { stream_id, target } => {
            encoder
                .array(3)
                .map_err(encode_error)?
                .u64(0)
                .map_err(encode_error)?;
            encode_stream_id(stream_id, encoder)?;
            encode_target(target, encoder)?;
        }
        Frame::StreamData {
            stream_id, data, ..
        } => {
            encoder
                .array(if cfg!(feature = "rm1") { 4 } else { 3 })
                .map_err(encode_error)?
                .u64(1)
                .map_err(encode_error)?;
            encode_stream_id(stream_id, encoder)?;
            #[cfg(feature = "rm1")]
            if let Frame::StreamData { offset, .. } = frame {
                encoder.u64(*offset).map_err(encode_error)?;
            }
            encoder.bytes(data).map_err(encode_error)?;
        }
        Frame::StreamFinish { stream_id } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(2)
                .map_err(encode_error)?;
            encode_stream_id(stream_id, encoder)?;
        }
        Frame::CloseStream { stream_id } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(3)
                .map_err(encode_error)?;
            encode_stream_id(stream_id, encoder)?;
        }
        Frame::ResetStream { stream_id, code } => {
            encoder
                .array(3)
                .map_err(encode_error)?
                .u64(4)
                .map_err(encode_error)?;
            encode_stream_id(stream_id, encoder)?;
            encoder.u64(*code).map_err(encode_error)?;
        }
        Frame::OpenDatagram { flow_id } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(5)
                .map_err(encode_error)?;
            encode_flow_id(flow_id, encoder)?;
        }
        Frame::Datagram { flow_id, data } => {
            encoder
                .array(3)
                .map_err(encode_error)?
                .u64(6)
                .map_err(encode_error)?;
            encode_flow_id(flow_id, encoder)?;
            encoder.bytes(data).map_err(encode_error)?;
        }
        Frame::CloseDatagram { flow_id } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(7)
                .map_err(encode_error)?;
            encode_flow_id(flow_id, encoder)?;
        }
        Frame::ResetDatagram { flow_id, code } => {
            encoder
                .array(3)
                .map_err(encode_error)?
                .u64(8)
                .map_err(encode_error)?;
            encode_flow_id(flow_id, encoder)?;
            encoder.u64(*code).map_err(encode_error)?;
        }
        Frame::Credit { scope, amount } => {
            encoder
                .array(3)
                .map_err(encode_error)?
                .u64(9)
                .map_err(encode_error)?;
            encode_credit_scope(scope, encoder)?;
            encoder.u64(*amount).map_err(encode_error)?;
        }
        #[cfg(feature = "rm1")]
        Frame::StreamAck { stream_id, offset } => {
            encoder
                .array(3)
                .map_err(encode_error)?
                .u64(10)
                .map_err(encode_error)?;
            encode_stream_id(stream_id, encoder)?;
            encoder.u64(*offset).map_err(encode_error)?;
        }
        Frame::Control(control) => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(11)
                .map_err(encode_error)?;
            encode_control(control, encoder)?;
        }
        Frame::Extension { identifier, data } => {
            encoder
                .array(3)
                .map_err(encode_error)?
                .u64(12)
                .map_err(encode_error)?;
            encoder.u64(*identifier).map_err(encode_error)?;
            encoder.bytes(data).map_err(encode_error)?;
        }
    }
    Ok(())
}

/// Encodes an OSP frame using the strict canonical CBOR profile.
pub fn encode_frame(frame: &Frame) -> Result<Vec<u8>, CborError> {
    let mut encoder = Encoder::new(Vec::new());
    encode_frame_inner(frame, &mut encoder)?;
    Ok(encoder.into_writer())
}

/// Decodes an OSP frame and rejects trailing or noncanonical CBOR.
pub fn decode_frame(input: &[u8]) -> Result<Frame, CborError> {
    let mut decoder = Decoder::new(input);
    let frame = decode_frame_inner(&mut decoder)?;
    if decoder.position() != input.len() {
        return Err(CborError::message("trailing CBOR data"));
    }
    check_canonical(input, &encode_frame(&frame)?)?;
    Ok(frame)
}

fn decode_frame_inner(decoder: &mut Decoder<'_>) -> Result<Frame, CborError> {
    let length = decoder
        .array()
        .map_err(decode_error)?
        .ok_or_else(|| CborError::message("indefinite-length arrays are not allowed"))?;
    let variant = decoder.u64().map_err(decode_error)?;
    match (variant, length) {
        (0, 3) => Ok(Frame::OpenStream {
            stream_id: decode_stream_id(decoder)?,
            target: decode_target(decoder)?,
        }),
        #[cfg(not(feature = "rm1"))]
        (1, 3) => Ok(Frame::StreamData {
            stream_id: decode_stream_id(decoder)?,
            data: decoder.bytes().map_err(decode_error)?.to_vec(),
        }),
        #[cfg(feature = "rm1")]
        (1, 4) => {
            let stream_id = decode_stream_id(decoder)?;
            let offset = decoder.u64().map_err(decode_error)?;
            let data = decoder.bytes().map_err(decode_error)?.to_vec();
            Ok(Frame::StreamData {
                stream_id,
                data,
                offset,
            })
        }
        (2, 2) => Ok(Frame::StreamFinish {
            stream_id: decode_stream_id(decoder)?,
        }),
        (3, 2) => Ok(Frame::CloseStream {
            stream_id: decode_stream_id(decoder)?,
        }),
        (4, 3) => Ok(Frame::ResetStream {
            stream_id: decode_stream_id(decoder)?,
            code: decoder.u64().map_err(decode_error)?,
        }),
        (5, 2) => Ok(Frame::OpenDatagram {
            flow_id: decode_flow_id(decoder)?,
        }),
        (6, 3) => Ok(Frame::Datagram {
            flow_id: decode_flow_id(decoder)?,
            data: decoder.bytes().map_err(decode_error)?.to_vec(),
        }),
        (7, 2) => Ok(Frame::CloseDatagram {
            flow_id: decode_flow_id(decoder)?,
        }),
        (8, 3) => Ok(Frame::ResetDatagram {
            flow_id: decode_flow_id(decoder)?,
            code: decoder.u64().map_err(decode_error)?,
        }),
        (9, 3) => Ok(Frame::Credit {
            scope: decode_credit_scope(decoder)?,
            amount: decoder.u64().map_err(decode_error)?,
        }),
        #[cfg(feature = "rm1")]
        (10, 3) => Ok(Frame::StreamAck {
            stream_id: decode_stream_id(decoder)?,
            offset: decoder.u64().map_err(decode_error)?,
        }),
        (11, 2) => Ok(Frame::Control(decode_control(decoder)?)),
        (12, 3) => Ok(Frame::Extension {
            identifier: decoder.u64().map_err(decode_error)?,
            data: decoder.bytes().map_err(decode_error)?.to_vec(),
        }),
        _ => Err(CborError::message("unknown or mismatched frame variant")),
    }
}

fn encode_stream_id(stream_id: &StreamId, encoder: &mut Encoder<Vec<u8>>) -> Result<(), CborError> {
    encoder.u64(stream_id.0).map_err(encode_error)?;
    Ok(())
}

fn decode_stream_id(decoder: &mut Decoder<'_>) -> Result<StreamId, CborError> {
    decoder.u64().map_err(decode_error).map(StreamId)
}

fn encode_flow_id(flow_id: &FlowId, encoder: &mut Encoder<Vec<u8>>) -> Result<(), CborError> {
    encoder.u64(flow_id.0).map_err(encode_error)?;
    Ok(())
}

fn decode_flow_id(decoder: &mut Decoder<'_>) -> Result<FlowId, CborError> {
    decoder.u64().map_err(decode_error).map(FlowId)
}

fn encode_target(target: &Target, encoder: &mut Encoder<Vec<u8>>) -> Result<(), CborError> {
    match target {
        Target::Hostname { hostname, port } => {
            encoder
                .array(3)
                .map_err(encode_error)?
                .u64(0)
                .map_err(encode_error)?;
            encoder.str(hostname).map_err(encode_error)?;
            encoder.u16(*port).map_err(encode_error)?;
        }
        Target::Ip { address, port } => {
            encoder
                .array(3)
                .map_err(encode_error)?
                .u64(1)
                .map_err(encode_error)?;
            match address {
                IpAddr::V4(address) => encoder.bytes(&address.octets()).map_err(encode_error)?,
                IpAddr::V6(address) => encoder.bytes(&address.octets()).map_err(encode_error)?,
            };
            encoder.u16(*port).map_err(encode_error)?;
        }
    }
    Ok(())
}

fn decode_target(decoder: &mut Decoder<'_>) -> Result<Target, CborError> {
    array(decoder, 3)?;
    match decoder.u64().map_err(decode_error)? {
        0 => Ok(Target::Hostname {
            hostname: decoder.str().map_err(decode_error)?.to_owned(),
            port: decoder.u16().map_err(decode_error)?,
        }),
        1 => {
            let bytes = decoder.bytes().map_err(decode_error)?;
            let port = decoder.u16().map_err(decode_error)?;
            let address = match bytes {
                [a, b, c, d] => IpAddr::V4(Ipv4Addr::new(*a, *b, *c, *d)),
                [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] => {
                    let octets = [
                        *a, *b, *c, *d, *e, *f, *g, *h, *i, *j, *k, *l, *m, *n, *o, *p,
                    ];
                    IpAddr::V6(Ipv6Addr::from(octets))
                }
                _ => return Err(CborError::message("invalid IP address length")),
            };
            Ok(Target::Ip { address, port })
        }
        _ => Err(CborError::message("unknown target variant")),
    }
}

fn encode_credit_scope(
    scope: &CreditScope,
    encoder: &mut Encoder<Vec<u8>>,
) -> Result<(), CborError> {
    match scope {
        CreditScope::Session => {
            encoder
                .array(1)
                .map_err(encode_error)?
                .u64(0)
                .map_err(encode_error)?;
        }
        CreditScope::Stream(stream_id) => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(1)
                .map_err(encode_error)?;
            encode_stream_id(stream_id, encoder)?;
        }
    }
    Ok(())
}

fn decode_credit_scope(decoder: &mut Decoder<'_>) -> Result<CreditScope, CborError> {
    let length = decoder
        .array()
        .map_err(decode_error)?
        .ok_or_else(|| CborError::message("indefinite-length arrays are not allowed"))?;
    match (decoder.u64().map_err(decode_error)?, length) {
        (0, 1) => Ok(CreditScope::Session),
        (1, 2) => Ok(CreditScope::Stream(decode_stream_id(decoder)?)),
        _ => Err(CborError::message("unknown credit scope")),
    }
}

fn encode_control(control: &Control, encoder: &mut Encoder<Vec<u8>>) -> Result<(), CborError> {
    match control {
        Control::Ping => {
            encoder
                .array(1)
                .map_err(encode_error)?
                .u64(0)
                .map_err(encode_error)?;
        }
        Control::Padding { length } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(1)
                .map_err(encode_error)?;
            encoder.u64(*length as u64).map_err(encode_error)?;
        }
        Control::PathProbe => {
            encoder
                .array(1)
                .map_err(encode_error)?
                .u64(2)
                .map_err(encode_error)?;
        }
        Control::Drain => {
            encoder
                .array(1)
                .map_err(encode_error)?
                .u64(3)
                .map_err(encode_error)?;
        }
        Control::Rekey => {
            encoder
                .array(1)
                .map_err(encode_error)?
                .u64(4)
                .map_err(encode_error)?;
        }
        Control::RenewEntitlement { certificate } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(5)
                .map_err(encode_error)?;
            encoder.bytes(certificate).map_err(encode_error)?;
        }
        Control::ManifestDelta { delta } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(6)
                .map_err(encode_error)?;
            encoder.bytes(delta).map_err(encode_error)?;
        }
        Control::TransportHint { hint } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(7)
                .map_err(encode_error)?;
            encoder.bytes(hint).map_err(encode_error)?;
        }
        Control::VersionUnsupported { supported } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(8)
                .map_err(encode_error)?;
            encoder
                .array(supported.len() as u64)
                .map_err(encode_error)?;
            for version in supported {
                encoder.u16(version.0).map_err(encode_error)?;
            }
        }
        Control::AuthFailed { coarse_code } => {
            encoder
                .array(2)
                .map_err(encode_error)?
                .u64(9)
                .map_err(encode_error)?;
            encoder
                .u64(auth_failure_code(*coarse_code))
                .map_err(encode_error)?;
        }
    }
    Ok(())
}

fn decode_control(decoder: &mut Decoder<'_>) -> Result<Control, CborError> {
    let length = decoder
        .array()
        .map_err(decode_error)?
        .ok_or_else(|| CborError::message("indefinite-length arrays are not allowed"))?;
    match (decoder.u64().map_err(decode_error)?, length) {
        (0, 1) => Ok(Control::Ping),
        (1, 2) => {
            let length = usize::try_from(decoder.u64().map_err(decode_error)?)
                .map_err(|_| CborError::message("padding length is out of range"))?;
            Ok(Control::Padding { length })
        }
        (2, 1) => Ok(Control::PathProbe),
        (3, 1) => Ok(Control::Drain),
        (4, 1) => Ok(Control::Rekey),
        (5, 2) => Ok(Control::RenewEntitlement {
            certificate: decoder.bytes().map_err(decode_error)?.to_vec(),
        }),
        (6, 2) => Ok(Control::ManifestDelta {
            delta: decoder.bytes().map_err(decode_error)?.to_vec(),
        }),
        (7, 2) => Ok(Control::TransportHint {
            hint: decoder.bytes().map_err(decode_error)?.to_vec(),
        }),
        (8, 2) => {
            let mut supported = BTreeSet::new();
            let length = decoder
                .array()
                .map_err(decode_error)?
                .ok_or_else(|| CborError::message("indefinite-length arrays are not allowed"))?;
            for _ in 0..length {
                supported.insert(Version(decoder.u16().map_err(decode_error)?));
            }
            Ok(Control::VersionUnsupported { supported })
        }
        (9, 2) => Ok(Control::AuthFailed {
            coarse_code: decode_auth_failure_code(decoder.u64().map_err(decode_error)?)?,
        }),
        _ => Err(CborError::message("unknown or mismatched control variant")),
    }
}

fn auth_failure_code(code: AuthFailureCode) -> u64 {
    match code {
        AuthFailureCode::Invalid => 0,
        AuthFailureCode::Expired => 1,
        AuthFailureCode::WrongPool => 2,
        AuthFailureCode::Replayed => 3,
    }
}

fn decode_auth_failure_code(code: u64) -> Result<AuthFailureCode, CborError> {
    match code {
        0 => Ok(AuthFailureCode::Invalid),
        1 => Ok(AuthFailureCode::Expired),
        2 => Ok(AuthFailureCode::WrongPool),
        3 => Ok(AuthFailureCode::Replayed),
        _ => Err(CborError::message("unknown auth failure code")),
    }
}

fn encode_timestamp(
    timestamp: &Timestamp,
    encoder: &mut Encoder<Vec<u8>>,
) -> Result<(), CborError> {
    encoder
        .array(2)
        .map_err(encode_error)?
        .u64(timestamp.0.as_secs())
        .map_err(encode_error)?
        .u32(timestamp.0.subsec_nanos())
        .map_err(encode_error)?;
    Ok(())
}

fn decode_timestamp(decoder: &mut Decoder<'_>) -> Result<Timestamp, CborError> {
    array(decoder, 2)?;
    let seconds = decoder.u64().map_err(decode_error)?;
    let nanos = decoder.u32().map_err(decode_error)?;
    if nanos >= 1_000_000_000 {
        return Err(CborError::message("invalid timestamp nanoseconds"));
    }
    Ok(Timestamp(Duration::new(seconds, nanos)))
}

fn encode_session_id(
    session_id: &SessionId,
    encoder: &mut Encoder<Vec<u8>>,
) -> Result<(), CborError> {
    encoder.bytes(&session_id.0).map_err(encode_error)?;
    Ok(())
}

fn decode_session_id(decoder: &mut Decoder<'_>) -> Result<SessionId, CborError> {
    let bytes = decoder.bytes().map_err(decode_error)?;
    let bytes: [u8; 16] = bytes
        .try_into()
        .map_err(|_| CborError::message("invalid session id length"))?;
    Ok(SessionId(bytes))
}

fn encode_pool_id(pool_id: &PoolId, encoder: &mut Encoder<Vec<u8>>) -> Result<(), CborError> {
    encoder.bytes(&pool_id.0).map_err(encode_error)?;
    Ok(())
}

fn decode_pool_id(decoder: &mut Decoder<'_>) -> Result<PoolId, CborError> {
    let bytes = decoder.bytes().map_err(decode_error)?;
    let bytes: [u8; 32] = bytes
        .try_into()
        .map_err(|_| CborError::message("invalid pool id length"))?;
    Ok(PoolId(bytes))
}

fn encode_entitlement_context_inner(
    context: &EntitlementContext,
    encoder: &mut Encoder<Vec<u8>>,
) -> Result<(), CborError> {
    encoder.array(3).map_err(encode_error)?;
    encode_pool_id(&context.pool_id, encoder)?;
    encode_session_id(&context.session_id, encoder)?;
    encode_timestamp(&context.now, encoder)
}

/// Encodes an entitlement verification context using strict canonical CBOR.
pub fn encode_entitlement_context(context: &EntitlementContext) -> Result<Vec<u8>, CborError> {
    let mut encoder = Encoder::new(Vec::new());
    encode_entitlement_context_inner(context, &mut encoder)?;
    Ok(encoder.into_writer())
}

/// Decodes an entitlement verification context and rejects noncanonical CBOR.
pub fn decode_entitlement_context(input: &[u8]) -> Result<EntitlementContext, CborError> {
    let mut decoder = Decoder::new(input);
    array(&mut decoder, 3)?;
    let context = EntitlementContext {
        pool_id: decode_pool_id(&mut decoder)?,
        session_id: decode_session_id(&mut decoder)?,
        now: decode_timestamp(&mut decoder)?,
    };
    if decoder.position() != input.len() {
        return Err(CborError::message("trailing CBOR data"));
    }
    check_canonical(input, &encode_entitlement_context(&context)?)?;
    Ok(context)
}

fn encode_resumption_ticket_inner(
    ticket: &ResumptionTicket,
    encoder: &mut Encoder<Vec<u8>>,
) -> Result<(), CborError> {
    encoder.array(4).map_err(encode_error)?;
    encode_session_id(&ticket.session_id, encoder)?;
    encode_pool_id(&ticket.pool_id, encoder)?;
    encode_timestamp(&ticket.expires_at, encoder)?;
    encoder.bytes(&ticket.opaque).map_err(encode_error)?;
    Ok(())
}

/// Encodes a resumption ticket using strict canonical CBOR.
pub fn encode_resumption_ticket(ticket: &ResumptionTicket) -> Result<Vec<u8>, CborError> {
    let mut encoder = Encoder::new(Vec::new());
    encode_resumption_ticket_inner(ticket, &mut encoder)?;
    Ok(encoder.into_writer())
}

/// Decodes a resumption ticket and rejects trailing or noncanonical CBOR.
pub fn decode_resumption_ticket(input: &[u8]) -> Result<ResumptionTicket, CborError> {
    let mut decoder = Decoder::new(input);
    array(&mut decoder, 4)?;
    let ticket = ResumptionTicket {
        session_id: decode_session_id(&mut decoder)?,
        pool_id: decode_pool_id(&mut decoder)?,
        expires_at: decode_timestamp(&mut decoder)?,
        opaque: decoder.bytes().map_err(decode_error)?.to_vec(),
    };
    if decoder.position() != input.len() {
        return Err(CborError::message("trailing CBOR data"));
    }
    check_canonical(input, &encode_resumption_ticket(&ticket)?)?;
    Ok(ticket)
}

/// Encodes a negotiation offer using strict canonical CBOR.
pub fn encode_offer(offer: &Offer) -> Result<Vec<u8>, CborError> {
    let mut encoder = Encoder::new(Vec::new());
    encoder.array(2).map_err(encode_error)?;
    encoder
        .array(offer.versions.len() as u64)
        .map_err(encode_error)?;
    for version in &offer.versions {
        encoder.u16(version.0).map_err(encode_error)?;
    }
    encoder
        .array(offer.capabilities.len() as u64)
        .map_err(encode_error)?;
    for capability in &offer.capabilities {
        encoder.str(&capability.0).map_err(encode_error)?;
    }
    Ok(encoder.into_writer())
}

/// Decodes a negotiation offer and rejects trailing or noncanonical CBOR.
pub fn decode_offer(input: &[u8]) -> Result<Offer, CborError> {
    let mut decoder = Decoder::new(input);
    array(&mut decoder, 2)?;
    let versions_len = decoder
        .array()
        .map_err(decode_error)?
        .ok_or_else(|| CborError::message("indefinite-length arrays are not allowed"))?;
    let mut versions = BTreeSet::new();
    for _ in 0..versions_len {
        versions.insert(Version(decoder.u16().map_err(decode_error)?));
    }
    let capabilities_len = decoder
        .array()
        .map_err(decode_error)?
        .ok_or_else(|| CborError::message("indefinite-length arrays are not allowed"))?;
    let mut capabilities = BTreeSet::new();
    for _ in 0..capabilities_len {
        capabilities.insert(Capability(decoder.str().map_err(decode_error)?.to_owned()));
    }
    let offer = Offer {
        versions,
        capabilities,
    };
    if decoder.position() != input.len() {
        return Err(CborError::message("trailing CBOR data"));
    }
    check_canonical(input, &encode_offer(&offer)?)?;
    Ok(offer)
}

/// Encodes a channel transcript binding using strict canonical CBOR.
pub fn encode_transcript_binding(binding: &TranscriptBinding) -> Result<Vec<u8>, CborError> {
    let mut encoder = Encoder::new(Vec::new());
    encoder
        .array(2)
        .map_err(encode_error)?
        .bytes(&binding.local)
        .map_err(encode_error)?
        .bytes(&binding.peer)
        .map_err(encode_error)?;
    Ok(encoder.into_writer())
}

/// Decodes a channel transcript binding and rejects noncanonical CBOR.
pub fn decode_transcript_binding(input: &[u8]) -> Result<TranscriptBinding, CborError> {
    let mut decoder = Decoder::new(input);
    array(&mut decoder, 2)?;
    let binding = TranscriptBinding {
        local: decoder
            .bytes()
            .map_err(decode_error)?
            .try_into()
            .map_err(|_| CborError::message("invalid local transcript binding length"))?,
        peer: decoder
            .bytes()
            .map_err(decode_error)?
            .try_into()
            .map_err(|_| CborError::message("invalid peer transcript binding length"))?,
    };
    if decoder.position() != input.len() {
        return Err(CborError::message("trailing CBOR data"));
    }
    check_canonical(input, &encode_transcript_binding(&binding)?)?;
    Ok(binding)
}

/// Encodes a negotiated OSP result using strict canonical CBOR.
pub fn encode_negotiated(negotiated: &Negotiated) -> Result<Vec<u8>, CborError> {
    let mut encoder = Encoder::new(Vec::new());
    encoder.array(3).map_err(encode_error)?;
    encoder.u16(negotiated.version.0).map_err(encode_error)?;
    encoder
        .array(negotiated.capabilities.len() as u64)
        .map_err(encode_error)?;
    for capability in &negotiated.capabilities {
        encoder.str(&capability.0).map_err(encode_error)?;
    }
    encoder
        .bytes(&negotiated.transcript_binding)
        .map_err(encode_error)?;
    Ok(encoder.into_writer())
}

/// Decodes a negotiated OSP result and rejects noncanonical CBOR.
pub fn decode_negotiated(input: &[u8]) -> Result<Negotiated, CborError> {
    let mut decoder = Decoder::new(input);
    array(&mut decoder, 3)?;
    let version = Version(decoder.u16().map_err(decode_error)?);
    let length = decoder
        .array()
        .map_err(decode_error)?
        .ok_or_else(|| CborError::message("indefinite-length arrays are not allowed"))?;
    let mut capabilities = BTreeSet::new();
    for _ in 0..length {
        capabilities.insert(Capability(decoder.str().map_err(decode_error)?.to_owned()));
    }
    let transcript_binding = decoder
        .bytes()
        .map_err(decode_error)?
        .try_into()
        .map_err(|_| CborError::message("invalid transcript binding length"))?;
    let negotiated = Negotiated {
        version,
        capabilities,
        transcript_binding,
    };
    if decoder.position() != input.len() {
        return Err(CborError::message("trailing CBOR data"));
    }
    check_canonical(input, &encode_negotiated(&negotiated)?)?;
    Ok(negotiated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Frame;

    #[test]
    fn ping_has_stable_known_bytes() {
        let frame = Frame::Control(Control::Ping);
        assert_eq!(encode_frame(&frame).unwrap(), vec![0x82, 0x0b, 0x81, 0x00]);
        assert_eq!(decode_frame(&[0x82, 0x0b, 0x81, 0x00]).unwrap(), frame);
    }

    #[test]
    fn frame_round_trips_stream_and_ip_target() {
        let frame = Frame::OpenStream {
            stream_id: StreamId(23),
            target: Target::Ip {
                address: IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)),
                port: 443,
            },
        };
        let encoded = encode_frame(&frame).unwrap();
        assert_eq!(decode_frame(&encoded).unwrap(), frame);
    }

    #[test]
    fn frame_decoder_rejects_trailing_and_indefinite_input() {
        assert!(decode_frame(&[0x82, 0x0b, 0x81, 0x00, 0xf6]).is_err());
        assert!(decode_frame(&[0x9f, 0x0b, 0xff, 0x81, 0x00]).is_err());
    }

    #[test]
    fn frame_decoder_rejects_overlong_integer() {
        assert!(decode_frame(&[0x82, 0x18, 0x0b, 0x81, 0x00]).is_err());
    }

    #[test]
    fn frame_decoder_rejects_unknown_variant() {
        assert!(decode_frame(&[0x82, 0xff, 0x81, 0x00]).is_err());
    }

    #[test]
    fn resumption_ticket_round_trips_and_rejects_trailing_data() {
        let ticket = ResumptionTicket {
            session_id: SessionId([1; 16]),
            pool_id: PoolId([2; 32]),
            expires_at: Timestamp(Duration::new(123, 456)),
            opaque: vec![3, 4, 5],
        };
        let encoded = encode_resumption_ticket(&ticket).unwrap();
        assert_eq!(decode_resumption_ticket(&encoded).unwrap(), ticket);

        let mut trailing = encoded;
        trailing.push(0);
        assert!(decode_resumption_ticket(&trailing).is_err());
    }

    #[test]
    fn offer_rejects_unsorted_canonical_set_encoding() {
        let encoded = vec![0x82, 0x82, 0x02, 0x01, 0x80];
        assert!(decode_offer(&encoded).is_err());
    }

    #[test]
    fn transcript_binding_round_trips() {
        let binding = TranscriptBinding {
            local: [7; 32],
            peer: [8; 32],
        };
        let encoded = encode_transcript_binding(&binding).unwrap();
        assert_eq!(decode_transcript_binding(&encoded).unwrap(), binding);
    }
}
