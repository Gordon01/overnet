# Implementation tasks

Epics derived from [RFC 0001](rfcs/0001-overnet-architecture.md) §11, [RFC 0002](rfcs/0002-osp-transport-selection.md) and [RFC 0003](rfcs/0003-cover-protocols.md). `§N` refers to RFC 0001, `0002 §N` to RFC 0002 and `0003 §N` to RFC 0003. Near-term epics are detailed; later epics get refined when their phase starts. A failed done criterion changes the design (O#) and is not waived.

| Epic | Phase | Depends on |
|---|---|---|
| [Spec lock](#spec-lock) | 0 | — |
| [OSP core](#osp-core) | 0–2 | Spec lock (O15) |
| [NAT lab](#nat-lab) | 1 | — |
| [Teleconf cover](#teleconf-cover) | 2 | OSP core, NAT lab |
| [HTTPS and HTTP/3 covers](#https-and-http3-covers) | 2 | OSP core |
| [Cover selection](#cover-selection) | 2 | OSP core |
| [DR-1 evaluation](#dr-1-evaluation) | 2 | Spec lock (O22), Teleconf cover, HTTPS and HTTP/3 covers |
| [Client](#client) | 2 | Teleconf cover or HTTPS and HTTP/3 covers |
| [Pool state](#pool-state) | 3 | Spec lock |
| [Observation](#observation) | 3 | Pool state, DR-1 |
| [Pool signing](#pool-signing) | 3–4 | Pool state |
| [Payment rail](#payment-rail) | 4 | Spec lock (O1, O2), Pool signing |
| [Node daemon](#node-daemon) | 2–4 | A selected cover profile, Pool state, Observation, Pool signing, Payment rail |
| [Adversarial review](#adversarial-review) | 5 | DR-1 evaluation, Payment rail, Node daemon |
| [NixOS module](#nixos-module) | future | Node daemon |

## Spec lock

Settle the decisions that block Phase 1–2 work.

- [x] Review RFC 0001 and RFC 0002; assign the project maintainer as accountable owner and triage target phases.
- [x] Select TON and its native Toncoin for the first pool; volatility is accepted (O1). Validate integration on testnet before real funds.
- [x] Select TON Core Multisig V2 for treasury custody and a separate, funded Merkle-claims contract with no claim expiry (O2).
- [x] Set the per-pool bond formula to `B = 2 × C_root`, where `C_root` is the maximum TON amount authorized for one payout root; slash only for provable equivocation on the same pool, epoch and nonce, with slashed TON going to the pool treasury (O6).
- [x] Set the minimum exit/abuse policy to operator choice; no mandatory legal-review gate (O13).
- [x] Choose deterministic CBOR via `minicbor` for Rust signed structures (O15); enforce the strict profile in implementation.
- [x] Approve E1–E3, classifier panel, held-out corpus and tie-break (O22) as maintainer.
- [x] Confirm observer defaults `k=8`, `θ=5`, `m=3` (D9), pending Phase 3 validation.
- [x] Withdraw Alternative B; carry OSP only inside widely used cover protocols (R11, RFC 0003).
- [ ] Re-approve O22 for cover profiles, including the multimedia-tunnel classifier and per-cover benign controls (0002 §5).

**Done:** maintainer sign-off; every O# has an owner and target phase.

## OSP core

Finish the transport-independent, sans-IO OSP core (§6.3, §6.5, §6.9). The current implementation includes stateful sessions, entitlement and resumption verifier interfaces, flow control, replay protection, and injected-clock timers. This scope defers wire encoding and decoder fuzzing.

- [x] Entitlement verifier trait: pool id, validity window, replay; maps to `AUTH_FAILED` codes (§6.5, §7.1).
- [x] Transcript-binding input to negotiation so the OSP hello is bound to the cover's secure channel (O3).
- [x] Per-stream and per-session flow-control credit accounting.
- [x] Stream and datagram state: open, data, close, reset; datagram size limit per path.
- [x] Anti-replay window over per-session packet numbers.
- [x] Keepalive, drain and rekey timers driven by an injected clock (no I/O, no wall clock).
- [x] Resumption ticket and RM0 (session resumes, streams reset); RM1 behind a feature flag pending O20.
- [ ] Canonical CBOR encoding for signed structures and OSP frames using `minicbor`, per O15.
- [x] Property tests for fail-closed (R13), no-downgrade (R14) and no-charge (R15) invariants.
- [ ] Fuzz the frame decoder (deferred with wire encoding).

**Done:** every §6.5 failure condition has a test; the decoder fuzzes clean; the crate stays I/O-free.

## NAT lab

Replace [U] NAT claims with data (§5.3, Phase 1).

- [ ] Linux network-namespace or `nixosTest` topologies: easy, hard (symmetric), CGNAT, UDP-blocked.
- [ ] iroh direct vs relayed success matrix per NAT pair.
- [ ] Small volunteer sample on real ISPs.
- [ ] Set the reachable-member ratio (D5) from the results; answer relay cost (O10).

**Done:** measured direct and relayed rates per NAT pair; D5 updated in RFC 0001.

## Teleconf cover

OSP inside a WebRTC video call (V-M, V-D, V-T; 0003 §4).

- [ ] Pick the first cover model (browser libwebrtc release or domestic app) and its owner (O23); capture reference traffic.
- [ ] Compare `str0m` and `webrtc` DTLS, STUN and RTP fingerprints against the model; no Pion-style quirks such as HelloVerifyRequest (O27).
- [ ] Signaling without a coordinator: ICE credentials and DTLS fingerprint via manifest and entitlement (O24).
- [ ] V-M carriage: OSP frames as RTP video frames, NACK/RTX repair, extra reliability only if needed (O25).
- [ ] Shaper: congestion-controlled rate within the model envelope; two-way and viewer modes; idle and call-duration behavior (O26).
- [ ] V-D data-channel carriage for comparison.
- [ ] V-T: TURN over TLS 443 on reachable members, using NAT lab results.
- [ ] Unauthenticated-probe behavior matches the model (O4).

**Done:** OSP sessions run over V-M, V-D and V-T in the lab with identical `osp-core` code; new protocol elements are listed for E4.

## HTTPS and HTTP/3 covers

OSP inside browser-like HTTPS and HTTP/3 (H-R, H-D, Q; 0003 §3).

- [ ] Browser-identical TLS ClientHello via `boring` or a rustls option; measure against the model (O5, O27).
- [ ] H-R borrowed-identity server and H-D own-domain HTTP/2 or WebSocket carriage.
- [ ] Q: HTTP/3 with a browser-like QUIC Initial.
- [ ] C3: plug-in cover trait (interface only).
- [ ] Channel binding via TLS exporter (O3); unauthenticated-probe behavior (O4).

**Done:** OSP sessions run over H-R, H-D and Q in the lab with identical `osp-core` code.

## Cover selection

Shared by all cover epics (0003 §5).

- [ ] Manifest-driven profile and model selection with stagger and local per-network success history; no fallback below declared minimums (R14).
- [ ] Bounded interference response (reconnect, rotate, switch) drawn from the model's behavior.
- [ ] Cover models as versioned data, updatable without changing `osp-core`.

## DR-1 evaluation

Produce the evidence for DR-1: which cover profiles ship (0002 §5–§6, 0003 §6, Phase 2).

- [ ] Lab harness holding endpoints, workloads and network conditions constant.
- [ ] Classifier panel (including a multimedia-tunnel classifier) and held-out corpus with per-cover benign controls from Spec lock.
- [ ] Fault injection: loss, RTT, path change, cover block, freeze after N packets, exit loss.
- [ ] Metrics: detection and false-positive rates with confidence intervals, handshake success, interruption, stream preservation, goodput.
- [ ] Fault tests for no fail-open, no downgrade and no new charge.
- [ ] Apply the E1–E4 rule; record the outcome in RFC 0002 §6 and summarize it in RFC 0001 §6.4.

**Done:** DR-1 resolved as a set of primary and fallback profiles, or none. No claim is made about real national firewalls.

## Client

Local client for end users (§6.5, §7.1).

- [ ] Local proxy (SOCKS5 and HTTP CONNECT); name resolution on the exit.
- [ ] Invite parsing, manifest verification, subset selection and failover (§5.2, §6.9).
- [ ] Fail-closed proxy behavior; user-visible active cover profile.
- [ ] Leak tests (DNS, IPv6, routing); decide TUN timing (O18).

**Done:** the client survives the DR-1 evaluation fault suite without fail-open.

## Pool state

`overnet-pool` crate, no I/O (§4, §7.3–§7.4, §8.2).

- [ ] Membership, admission caps and diversity rules.
- [ ] Manifest and subset manifests with Merkle proofs.
- [ ] Slot and epoch derivation from the chain clock.
- [ ] Verdict aggregation and payout math (u128, dust carry, `P_e = 0` rollover).
- [ ] Property tests: payout sum ≤ revenue, determinism, uptime-only inputs (R6).
- [ ] Deterministic simulation with churn, correlated outages and collusion (§8.3).

**Done:** simulation matches the §8.3 model; accounting properties hold.

## Observation

Uptime evidence on real nodes (§8, Phase 3).

- [ ] Probe entitlement that grants no traffic and creates no charge.
- [ ] Probe over a DR-1 cover profile with a challenge bound to a fresh chain value.
- [ ] Signed reports, gossip and the rotating collector.
- [ ] Egress canary (O8) and probe indistinguishability study (O9).
- [ ] Tune parameters and seed timing on a multi-node testbed (O16).

**Done:** honest false-down < 1% under measured churn; forge and deny rates within the §8.3 model.

## Pool signing

FROST-Ed25519 for the pool key (§4.3, §7.1).

- [ ] DKG at genesis.
- [ ] `t`-of-`n` signing of entitlements and manifests; any member as signing coordinator.
- [ ] Resharing when the member set changes, keeping `pool_id` stable (O7).

**Done:** entitlements and manifests verify against `pool_id` across membership changes.

## Payment rail

`overnet-rail` against a testnet only (§7.2, Phase 4).

- [ ] `PaymentRail` trait and a TON adapter for native Toncoin; evaluate `tonlib-rs` and its native build requirements.
- [ ] TON Core Multisig V2 treasury and dedicated payout/bond contract per O2; maintainer-led security review before real funds.
- [ ] Set `C_root` and the resulting numeric bond `B` in TON at pool genesis; keep both fixed while members are active.
- [ ] End-to-end flow: pass → entitlement → epoch root → claim.
- [ ] One-epoch challenge window: verify individual root-approval signatures and slash provable equivocation to the pool treasury.

**Done:** deterministic accounting on testnet; no real funds involved.

## Node daemon

`overnetd` integrating exit, probes, gossip and signing (§3.2, §12).

- [ ] Exit forwarding with exit policy (O13).
- [ ] Member gossip and pool state sync.
- [ ] Probe responder and observer roles.
- [ ] Config from file, environment and credential paths; no interactive setup; graceful reload (§12).

**Done:** a multi-node pool runs end to end on testnet.

## Adversarial review

Security before any pilot (Phase 5).

- [ ] External review of the OSP and crypto composition, and of cover carriage and shaping.
- [ ] External review of the treasury contract.
- [ ] Sybil and collusion simulations (§9).
- [ ] Red-team active probing and enumeration (L4).

**Done:** no unresolved high findings; pilot funding limits defined separately.

## NixOS module

Package `overnetd` as a hardened service (§12, R10).

- [ ] Module with the §12 options; secrets as paths only.
- [ ] `nixosTest` scenarios reusing the NAT lab lab.

**Done:** the module deploys a pool member in a VM test.
