# RFC 0002: OSP transport selection (DR-1)

| | |
|---|---|
| Status | Draft for review, **amended by [RFC 0003](0003-cover-protocols.md)**: Alternative B is withdrawn and DR-1 now selects cover profiles. **Undecided** |
| Depends on | [RFC 0001](0001-overnet-architecture.md). Tags (R#, A#, D#, O#, L#) and `0001 §N` refer to it; terms are in the [glossary](glossary.md) |
| Closes | O19 (DR-1), together with O21 and O22 |

## 1. Context

RFC 0001 fixes the transport-independent OSP semantics (0001 §6.3), the rules R13–R16 (0001 §6.5), the crypto policy (D8, 0001 §6.7) and recovery (0001 §6.9). This RFC compares the two ways to carry OSP and records how to choose between them.

Published studies show that both standard-protocol fingerprints and custom encrypted traffic can be classified or blocked (§7). They concern other tools: **A and B have not been measured**, so the choice must follow the lab evaluation in §5 rather than an assumed censorship guarantee. Once DR-1 is decided, this RFC is closed and its outcome is summarized in 0001 §6.4.

**Amendment (RFC 0003).** Overnet no longer owns a wire image. B is withdrawn: B-1 is an unknown protocol that censors in the primary market block, and B-2 means maintaining an imitation. A is generalized. OSP runs inside **cover profiles**, which are widely used protocols produced by real or faithful stacks, including WebRTC video calls (RFC 0003 §3). §4 is kept for the record. §5 compares cover profiles, and §6 records what DR-1 now selects.

## 2. Definitions

| | **A: Overnet over a standard secure transport** | **B: a new packet/transport design over an established secure channel** |
|---|---|---|
| What Overnet writes | The OSP core (0001 §6.3) only: sessions, streams, frames, entitlement, resumption | The OSP core **plus** a new packet format, connection IDs, loss detection and retransmission, congestion control, pacing, path validation and migration, and the wire image |
| What it reuses | A complete transport: QUIC with TLS 1.3, or TLS 1.3 over TCP with a multiplexer. Packetization, loss recovery, congestion control, the secure channel and normally the wire image all come with it | Only an established **handshake and AEAD** (a Noise pattern via `snow`, or the TLS 1.3 handshake and packet-protection keys via rustls's `quic` module). **No transport is reused** |
| Owner of the wire image | The standard stack (and its library fingerprint) | Overnet |
| Owner of loss recovery | The transport | Overnet |
| Reached by | Choosing transports from a list (C1 iroh/QUIC, C2 TLS 1.3/TCP, C3 third-party plug-in slot) | Designing and specifying packets |

**B is not a second plug-in for A.** A plug-in transport (C3) carries opaque bytes beneath A's session layer, so it inherits A's framing, reliability and loss recovery. B replaces exactly the layer that A takes as given. A design with a custom secure channel is excluded by D8 and is neither A nor B.

B is a family. The two members that must be tested separately are **B-1, unshaped** (high-entropy, no deliberate resemblance to anything) and **B-2, shaped** (deliberately resembling a named protocol, with someone maintaining the resemblance). Evidence says B-1 can fall into a blocked class [V: Wu et al. 2023] and B-2 re-opens the imitation-distinguishability problem [V: Frolov & Wustrow 2019]; neither result was measured on Overnet.

## 3. Alternative A: Overnet over a standard secure transport

**Connection sequence**

| # | Step | Decided before connecting, or inside the channel? | What an on-path observer sees |
|---|---|---|---|
| 1 | Client reads the signed manifest: exit key, endpoint hints, listed transports, minimum OSP version | **Before connecting** (preconnection bootstrap: invite and manifest, 0001 §5.2) | Nothing on this path, unless the manifest is fetched over a watched path |
| 2 | Choose a transport from the manifest list; start the next after a stagger if there is no answer ("happy eyeballs"); remember the last working one locally | Before connecting | UDP to the exit (or relay) IP, then possibly TCP to port 443 |
| 3 | Transport handshake: QUIC Initial carrying a TLS 1.3 ClientHello (C1) or a TLS ClientHello over TCP (C2). The exit is authenticated by its Ed25519 key | Before OSP: the transport's own QUIC/TLS version negotiation, accepted only at or above the manifest minimum | ClientHello with the library's fingerprint, SNI and ALPN as configured; QUIC Initial protection keys derive from public values, so Initial contents are readable on path [K]; certificate visible for TLS 1.2 only, not for 1.3 [K] |
| 4 | Inside the channel the client sends the OSP hello: supported OSP versions, capabilities and the entitlement certificate, bound to the handshake transcript (binding: O3) | **Inside the channel** | Encrypted; sizes and timing only |
| 5 | The exit checks the certificate signature (pool key), validity window, pool id and replay, then answers `SESSION_OK` (chosen version, `SessionID`, resumption ticket) or a failure frame (0001 §6.5) | Inside | Encrypted |
| 6 | Streams and datagrams run on the transport's own loss recovery and congestion control | Inside | Encrypted traffic with the transport's standard packet shape |

**Failure sequences**

| Failure | What happens | Charge |
|---|---|---|
| UDP/QUIC blocked (C1) | Handshake times out; next manifest transport (C2) starts after the stagger. No OSP state was created | None |
| TCP reset or TLS failure (C2) | Next transport or next exit; the failure is recorded locally as endpoint evidence only | None |
| Authenticated, OSP version unsupported | `VERSION_UNSUPPORTED` inside the channel, then close (0001 §6.5) | None |
| Entitlement invalid, expired, wrong pool or replayed | `AUTH_FAILED` inside the channel, then close (0001 §6.5) | None |
| Transport connection lost mid-session | Same-exit recovery or different-exit failover per 0001 §6.9 | None |

**Rust and library responsibilities**

| Part | Library | Scope |
|---|---|---|
| QUIC, loss recovery, congestion control, hole punching, relay fallback, dial-by-key | `iroh` for C1 [V: docs]; customizing the ClientHello, ALPN, certificate or relay behavior is [U] | Reused; Overnet does not own it |
| TLS 1.3 over TCP | `rustls` [V: 0.23.46] and a stream multiplexer (0001 §10) for C2 | Reused |
| Third-party plug-in transport | Overnet trait or external process (C3) | Interface only |
| OSP core: frames, sessions, entitlement check, resumption, RM1 buffers if chosen, padding policy | **Overnet** | The only new protocol code under A |

**Costs and limitations (A)**

- The wire image is the standard stack's. QUIC Initial and ClientHello fingerprints are visible, and censors are reported to parse QUIC SNI [K]. Iran blocked HTTP/3 and QUIC almost entirely in Sep 2022 [V], so C1 alone can fail wholesale.
- rustls's ClientHello differs from browsers [K]. Self-signed or raw-public-key certificates are anomalous against ordinary web servers [K]. A real website in front is not available to NAT'd members (O5).
- The responder answers any prober unless special handling is added (O4); the handling is unverified [U].
- Changing the fingerprint depends on what the chosen libraries expose, and `iroh`'s custom-transport interface is marked unstable [K].
- Reused: NAT traversal, loss recovery, congestion control and review history, so the new-protocol review surface is the smallest of the two and R2 is the cheapest to meet.
- C2 carries UDP flows inside a TCP stream, with head-of-line blocking (L15). CDN-fronted or domain-fronted transports need dedicated infrastructure (conflicts with R1) and are not considered.

## 4. Alternative B: a new packet/transport design over an established secure channel (withdrawn)

Withdrawn by RFC 0003 §1. The analysis below is kept for the record and is not evaluated in §5.

**Connection sequence**

| # | Step | Decided before connecting, or inside the channel? | What an on-path observer sees |
|---|---|---|---|
| 1 | Client reads the signed manifest: exit key, endpoint hints, the **wire profile(s)** active for this exit, minimum OSP version | **Before connecting.** The wire profile cannot be negotiated on the wire: the exit must parse the very first packet before it can trust anyone (O21) | Nothing on this path |
| 2 | Client sends the first flight in the profile's format: connection ID plus the first handshake message (a Noise pattern in which the exit's key is known from the manifest, or a TLS 1.3 handshake without TLS records) | Before the channel exists | A UDP (or TCP) flow with no SNI, ALPN or certificate; first-packet length and entropy set by the profile |
| 3 | The exit answers **only** if the first flight authenticates. Unknown profile, garbage or replay gets silence (at most up to two active profiles are trial-processed per packet, a cost recorded in O21) | Before the channel | Silence to probes. Silence is itself distinguishable from ordinary servers [K] |
| 4 | Handshake completes. The client sends the OSP hello (versions, capabilities, entitlement certificate) bound to the transcript | **Inside the channel** | Encrypted; sizes and timing only |
| 5 | The exit checks the certificate as in A and answers `SESSION_OK` or a failure frame (0001 §6.5) | Inside | Encrypted |
| 6 | Data flows in Overnet packets: per-packet numbers as AEAD nonces, an anti-replay window, acknowledgments, retransmission, congestion control, pacing, and path validation on address change (modeled on QUIC [K]) | Inside | Overnet's own packet-size and timing shape |

**Failure sequences**

| Failure | What happens | Charge |
|---|---|---|
| Unknown wire profile or malformed first flight | Exit stays silent. The client sees a timeout, which looks identical to blocking, and moves to the next manifest entry. A timeout is **never** a reason to try a weaker profile (R14) | None |
| Handshake replay or stale timestamp | Silent drop (replay cache and freshness window) | None |
| Authenticated, OSP version unsupported / entitlement invalid | Same in-channel frames as A (0001 §6.5) | None |
| Packet loss | Overnet's retransmission and backoff; persistent black hole leads to the same-exit or different-exit rules of 0001 §6.9 | None |
| NAT rebinding or address change | Same connection ID from a new address triggers path validation; the old path is not trusted until validated [K] | None |

**Rust and library responsibilities**

| Part | Library | Scope |
|---|---|---|
| Handshake and AEAD | `snow` [V: 0.10.3] with its `StatelessTransportState`, whose `write_message` takes an explicit `nonce: u64` [V: docs.rs]. Alternatively `rustls::quic` keys and header-protection keys [V: module exists]. Fitness for datagram use outside their intended setting is [U] | Established primitives only (D8). **Replay window and nonce-reuse discipline are Overnet's** |
| Sockets, pacing, buffers | `tokio`, `socket2` [V: 0.6.5], `bytes` [V: 1.12.2] | Plumbing only |
| Loss detection, congestion control, packet pacing, PMTU | **Overnet**, either written or adapted from a QUIC implementation (`quinn-proto` [V: 0.11.19], `noq-proto` [V: 1.5.0]). Extracting a transport state machine from those crates is not a documented use [U] | The largest new code under B |
| NAT traversal and relaying of B's packets | **Overnet.** Whether `iroh`'s hole-punching and relay can carry non-iroh packets is [U]; if not, B needs its own, or reachable members as relays (0001 §5.3) | Affects R2 directly |
| OSP core | **Overnet**, shared with A | Same code as A |

**Costs and limitations (B)**

- Overnet owns every new protocol component, so the security-analysis surface (packet format, state machines, loss and congestion control, nonce schedule, replay handling) is largest and needs maintainer-led review (Phase 5).
- Benefits are possible, not demonstrated: no ClientHello, SNI or library fingerprint; a probe-silent responder by construction; the wire image can change without touching the OSP core.
- The wire profile must be distributed before connecting, so every profile change reaches clients through the manifest (O21).
- B-1 may be classified as a "fully encrypted" flow [V]. B-2 needs a named model, plus someone who tracks it as the model changes (O21).
- Silence to probes and the lack of any standard-looking behavior may itself be a signal [K]; this is measured in §5 rather than assumed.

## 5. Matched evaluation and decision rule

Compare the cover profiles of RFC 0003 §3 (V-M, V-D, V-T, H-R, H-D, Q) in a lab against ordinary traffic controls of the same cover: real browser WebRTC calls, browser HTTPS and browser HTTP/3. Hold endpoints, workloads and network conditions constant; predeclare the classifier panel, sample size, held-out data and analysis before testing (O22). Report detection and false-positive rates with confidence intervals, plus handshake success, interruption, stream recovery and goodput under injected faults. Do not test against live censored networks.

**Proposed budgets (O22; approve before testing):**

| ID | Budget |
|---|---|
| E1 | Detection upper 95% confidence bound ≤ 10% at false-positive rate ≤ 1% for each predeclared classifier |
| E2 | Same-exit interruption p95 ≤ 5 s and p99 ≤ 15 s; different-exit p95 ≤ 10 s; handshake success ≥ 99% clean and ≥ 95% at 5% loss / 150 ms RTT; full stream preservation within `T_hold` if RM1 is claimed |
| E3 | Median clean-link goodput ≥ 75% of the direct lab path |
| E4 | Report the number of new protocol elements requiring dedicated security analysis |

An alternative is eligible only if it meets E1–E3 for every workload. If only one is eligible, select it. If both are eligible, prefer the one with detection at least five percentage points lower; otherwise prefer the smaller E4 review surface. If neither qualifies, select neither and leave R11 open. Do not relax budgets after seeing results. Passing this lab evaluation is not evidence of resistance to real or adaptive censors (L3, L17).

**Maintainer-approved Spec-lock decision:** retain E1–E3 and the tie-break above. The project maintainer owns approval of the evaluation. Pre-register a panel containing (1) protocol/handshake fingerprint rules, (2) fixed DPI/rule-based signatures, and (3) a statistical flow classifier using packet direction, size and timing only, trained on a separate corpus. Pin each implementation and configuration before collecting held-out data. Split by full capture session, endpoint pair and network condition, not by packets from the same flow. Use independent sessions as the statistical unit. Collect at least 300 independent tunnel sessions per alternative/workload/condition and at least 299 independent benign controls per workload/condition. With zero false positives, 299 controls give a one-sided exact 95% upper bound below 1%. Set any larger sample size before collection using a power analysis; report a failing observed rate rather than extending or tuning the held-out sample to pass. The maintainer must approve the panel and corpus before Phase 2.

**RFC 0003 change, pending re-approval of O22:** "alternative" above now means a cover profile. The panel adds (4) a multimedia-tunnel classifier in the style of Barradas et al. 2018, applied to V-\* profiles against real call controls. The 300/299 sample rule applies per profile. The approval above covered A/B; the maintainer must re-approve the panel and corpus for cover profiles before Phase 2.

## 6. Decision record DR-1 (O19): client↔exit transport alternative

| Field | Content |
|---|---|
| Status | **Undecided.** B withdrawn (RFC 0003); no cover profile selected yet |
| Question | Which cover profiles (RFC 0003 §3: V-M, V-D, V-T, H-R, H-D, Q) are primary and fallback for OSP? Formerly A (C1/C2) vs B (B-1/B-2) |
| Decision procedure | §5: predeclared budgets E1–E4 and the eligibility/tie-break rule, applied per profile; any number of eligible profiles may be selected, ordered by the tie-break |
| Decision owner | Reviewers, on the Phase 2 results |
| Already fixed for every profile | Semantics (0001 §6.3), no custom cryptography (D8), R13 no fail-open, R14 no downgrade, R15 no new charge, R16 explicit failure (0001 §6.5), recovery rules (0001 §6.9) |
| Effect on the rest of the design | Pools, payments, entitlements and uptime payouts (0001 §4, 0001 §7) do not change. The manifest lists cover profiles and models |
| Consequence if profiles are selected | Their carriage, shaper and cover models (RFC 0003 §4–§5) are built; `iroh` remains for the pool control plane (D2) and does not face clients |
| Consequence if neither | R11 stays open; honest statement that no tested design meets the budgets |

**Evidence still needed:** lab results; fingerprint fidelity of the Rust cover stacks (O27); unauthenticated-probe behavior (O4); V-\* signaling and carriage (O24, O25); secure-channel binding (O3); and maintainer review capacity. The maintainer must freeze and approve the budgets and test methodology before Phase 2 (O22).

## 7. References

- Wu et al., *How the Great Firewall of China Detects and Blocks Fully Encrypted Traffic*, USENIX Security 2023 — https://www.usenix.org/conference/usenixsecurity23/presentation/wu-mingshi
- Alice et al., *How China Detects and Blocks Shadowsocks*, IMC 2020 — https://gfw.report/publications/imc20/en/
- Frolov & Wustrow, *The use of TLS in Censorship Circumvention*, NDSS 2019 — https://www.ndss-symposium.org/ndss-paper/the-use-of-tls-in-censorship-circumvention/
- OONI et al., *Iran technical multistakeholder report* (Sep–Oct 2022) — https://ooni.org/post/2022-iran-technical-multistakeholder-report/
- Barradas, Santos & Rodrigues, *Effective Detection of Multimedia Protocol Tunneling using Machine Learning*, USENIX Security 2018 — https://www.usenix.org/conference/usenixsecurity18/presentation/barradas
- iroh, rustls, snow, quinn-proto and noq-proto documentation; verify versions and APIs when dependencies are selected
