# osp-core

`osp-core` is Overnet's transport-independent, sans-IO OSP session state
machine. It provides transcript-bound negotiation, adapter-driven entitlement
and resumption checks, logical stream/datagram frames, flow control, replay
protection, and injected-clock timers. Adapters are responsible for
authentication, verification, frame encoding, and transport I/O.

The public `cbor` module provides strict deterministic CBOR for logical frames
and signed/verifier-facing negotiation and resumption structures. Encoders use
definite-length fixed arrays and shortest integer encodings; decoders reject
indefinite lengths, tags, trailing data, unknown variants, and noncanonical
encodings.

The default build uses RM0 session resumption, which resets streams and
datagrams. Enable the `rm1` feature to opt into bounded stream recovery with
byte offsets and acknowledgements; configure it with `SessionConfig`.

Run the crate tests with `nix develop -c cargo test -p osp-core`; include
`--all-features` to test RM1 as well.
