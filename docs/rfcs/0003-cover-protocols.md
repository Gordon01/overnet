# RFC 0003: Cover protocols and wire camouflage

| | |
|---|---|
| Status | Draft for review. Amends [RFC 0001](0001-overnet-architecture.md) (R11, §6) and [RFC 0002](0002-osp-transport-selection.md) (withdraws Alternative B, redefines DR-1) |
| Depends on | RFC 0001 tags (R#, A#, D#, O#, L#); terms are in the [glossary](glossary.md) |
| Closes | Nothing yet. Opens O23–O27; DR-1 now selects cover profiles (§6) |

## 1. Problem and principle

Censors in the primary market (Russia, O1) block or throttle traffic they cannot attribute to a known application. Reported Russian measures:

- An allow-list by TLS SNI and by destination CIDR. Connections to foreign datacenter networks freeze after about 25 packets or 15–20 KB, on TCP and UDP alike, whether or not the traffic is genuine HTTPS [V: net4people#490, Jun 2025].
- Tor's Snowflake was blocked by DTLS implementation fingerprints: in Pion's ServerHello, then its ClientHello, then its HelloVerifyRequest [V: Bocovich et al. 2024 §5.1].
- In China, "fully encrypted" traffic is blocked [V: Wu et al. 2023]. The same is reported for unknown protocols in Russia [K: user report].

An Overnet-owned wire image (RFC 0002 B-1) is therefore a liability. A hand-built imitation (B-2) re-opens the "parrot" problem [K: Houmansadr et al. 2013; V: Frolov & Wustrow 2019].

**Principle (maintainer direction):** Overnet does not own a wire protocol. Every byte on the wire belongs to a **cover protocol**: a protocol in wide everyday use, produced by a real implementation of that protocol or one that matches it closely.

- OSP (RFC 0001 §6.3) is reduced to **inner session semantics**. It is only ever carried encrypted inside the cover.
- What Overnet adds on the wire is limited to **how much it sends and when**: the shaper (§4). Adding protocol fields of its own is excluded.
- Cryptography stays within D8. DTLS-SRTP, TLS 1.3 and QUIC-TLS are established constructions.

## 2. Layers

| Layer | Owner | Notes |
|---|---|---|
| OSP core | Overnet (`osp-core`) | Unchanged semantics; never visible on the wire |
| Carriage | Overnet, specified per profile | Maps OSP frames onto the cover's units: RTP frames, a data channel, HTTP bodies or QUIC streams. It adds reliability where the cover is unreliable, and these elements are counted in E4 |
| Shaper | Overnet, per profile | Fits the timing, sizes, rate and direction ratio to the cover's traffic model (§4) |
| Cover stack | Reused library | Handshake, wire image and fingerprint. Must match a named population (browser or app version), not an invented one |
| Path | Cover-native where possible | ICE/TURN for WebRTC; TCP/UDP to reachable members or relays otherwise (RFC 0001 §5.3) |

## 3. Cover catalog

Fit criteria:

- R2 (NAT);
- how many people use the cover in Russia;
- whether the population behaves like a tunnel, in throughput and direction ratio;
- fingerprint exposure;
- whether the Rust stack exists.

Russia status is [K] unless marked.

| ID | Cover | NAT fit (R2) | Shape fit for a tunnel | Fingerprint / probe exposure | Russia notes | Rust stack |
|---|---|---|---|---|---|---|
| **V-M** | WebRTC video call: ICE/STUN, DTLS-SRTP, RTCP; OSP in RTP video payload | **Native**: ICE was built for P2P through NAT, and TURN is the cover's own relay | Bounded by the call bitrate. Two-way video is symmetric; a receive-only participant (webinar, screen-share viewer) is downstream-heavy | DTLS, STUN attributes, RTP header extensions and RTCP mix must match libwebrtc [V: Snowflake]. Multimedia tunnels have been ML-detected [V: Barradas et al. 2018]; carrying data inside a real encoder is claimed to resist this [K: Protozoa 2020] | P2P calls are ordinary traffic. WhatsApp and Telegram calls were restricted in 2025 [K], so do not imitate a restricted app | `str0m` 0.26 (sans-IO; DTLS via aws-lc-rs, OpenSSL, rust-crypto and others) [V: crates.io]; `webrtc` 0.21 [V]. Fidelity to Chrome is [U] |
| V-D | WebRTC data channel (SCTP over DTLS) | Native, as V-M | Unconstrained by the codec | Snowflake's choice; "data channel only, no media" is observable [V: Bocovich et al. 2024] | As V-M | Same |
| V-T | V-M or V-D relayed by TURN over TLS/TCP 443 | For UDP-blocked clients; a reachable member is the TURN server (D5) | As V-M plus TCP head-of-line (L15) | Adds a TLS ClientHello and a TURN server identity | Freeze rules apply to foreign datacenter relays [V: #490] | TURN server crates [U] |
| H-R | TLS 1.3/TCP with a browser ClientHello, server borrowing a real site's identity (REALITY-style) | Needs an inbound TCP port on a member | Arbitrary byte streams, like web browsing | ClientHello must be browser-identical; the IP/SNI mismatch is visible | SNI and CIDR allow-lists [V: #490] make a residential IP with a foreign SNI suspicious. In wide use today [K] | No maintained Rust uTLS equivalent known [U]; `boring` 5.6 (BoringSSL) [V] |
| H-D | HTTPS with own domain and certificate: HTTP/2, WebSocket or XHTTP-style split requests | Needs an inbound port and a domain (conflicts with R2 for NAT'd members) | As H-R | Consistent certificate and site; active probes see a real site | Same allow-list risk; no borrowed identity | `rustls`/`boring` plus `hyper`/`h2` [K] |
| Q | HTTP/3 (QUIC) with a browser fingerprint; MASQUE-like or Hysteria2/TUIC-like | UDP, iroh-style hole punching possible | Good | QUIC Initial readable on path [K] | QUIC to foreign hosts reported blocked [K]; Iran blocked it wholesale in 2022 [V] | `quinn` [K]; browser-identical Initial is [U] |
| C3 | External plug-in (e.g. an Xray or sing-box process) | Plug-in's | Plug-in's | Plug-in's | Plug-in's | Interface only (RFC 0002 §3) |

The following are **not considered**:

- Domain fronting and CDN-fronted transports need dedicated infrastructure (R1).
- DNS tunneling has low throughput and is easy to spot by volume [K].
- iroh/QUIC with raw public keys has a distinctive ALPN and certificates [K]. `iroh` remains the member control plane (D2) and does not face clients.

**Lead candidate: V-M.** It is the only cover whose population is P2P, UDP, NAT-traversing and continuous both ways. Most exits are residential machines behind NAT (A6), and that is exactly where WebRTC calls run. Members inside Russia on residential ISPs also avoid the datacenter freeze rule [V: #490 applies to foreign datacenter ASNs]. Whether V-M is selected is decided by §6, not by this argument.

## 4. Teleconference profile (V-M)

| Element | Specification | Evidence |
|---|---|---|
| Model | A named, versioned **cover model**: one browser/libwebrtc release or one domestic app, with its DTLS hello, STUN attributes, RTP header extensions, codec, and RTCP feedback types and rates | Fingerprints must match a real population; Pion's quirks were blocked [V: Bocovich et al. 2024] |
| Handshake | ICE connectivity checks, then a DTLS 1.2 handshake with the model's extensions. No HelloVerifyRequest unless the model sends one. Exit authentication by the DTLS certificate fingerprint taken from the signed manifest | [V: Snowflake HVR rule]; binding to OSP is O3 |
| Signaling | No live signaling server (R1). The client already holds the member's cover parameters from the subset manifest. ICE ufrag/pwd come from the entitlement flow. A media flow with no preceding signaling exchange may itself be a signal | O24 |
| Carriage | OSP frames are split into RTP payloads grouped as "video frames": keyframe periodicity, marker bits and timestamps on the model's clock. Loss is repaired with the model's own NACK/RTX streams; retransmission beyond them is an OSP-level element (E4) | SRTP encrypts payload, not RTP headers [K: RFC 3711]; header extensions are visible unless the model uses cryptex [K: RFC 9335] |
| Rate | The cover's congestion control (GCC/TWCC-like) sets the send rate, capped by the model's bitrate envelope | `str0m` includes bandwidth estimation [K] |
| Direction | Per-session mode: *two-way call* (symmetric, with client upstream padding up to the envelope) or *viewer* (downstream video, upstream audio and RTCP). Chosen by the shaper from demand, within manifest-allowed modes | Browsing is asymmetric and calls are not; the mismatch is a known distinguisher [K] |
| Idle | Media keeps flowing at the model's idle rate while the session is open. Sessions end like calls end, within the model's duration distribution | Continuous media costs bandwidth, especially on mobile |
| Probes | STUN requests without valid ICE credentials get the model's behavior, which in libwebrtc is presumably silent drop. DTLS from unknown peers is never accepted. No OSP response before authentication | Browser behavior is [U]; O4 |
| Fallback | V-T over TURN/TLS 443 via reachable members | Freeze rules for foreign datacenters apply [V: #490] |

**Throughput ceiling (L18).** A V-M session carries at most what a plausible call carries: low single-digit Mbit/s [K]. Bulk downloads are slow by design. Exceeding the envelope makes the flow distinguishable, so the shaper queues rather than bursts.

## 5. Dynamic adjustment

Adaptation happens at three levels. All three keep R13–R16.

| Level | Adapts | Inputs | Rules |
|---|---|---|---|
| 1. Profile selection | Which cover profile and model to dial, and in what order | Signed manifest (allowed profiles, models, minimums); local success history per network (ASN or SSID hash, never uploaded) | Manifest-listed only. Staggered start ("happy eyeballs"). A failure or timeout never selects a profile below `min_cover_profile` (R14). Profile changes reach clients by manifest, not by negotiation on the wire |
| 2. Shaping | Rate, frame sizes, two-way or viewer mode, padding | Demand from OSP queues; the cover's congestion signal; the model's envelope | Never leave the model's envelope. Queue instead. Padding is cover media, not an OSP-visible field |
| 3. Interference response | Reconnect, rotate path or relay, switch profile | Freezes, resets, abnormal loss and silent drops measured locally | Rate-limited and drawn from the model's own reconnect behavior. Mass reconnects (e.g. #490's thousands of connections per 50 MB) are a signal in themselves. Evidence feeds level 1 only |

Choose among real models. Do not invent per-client randomized fingerprints, because a fingerprint no real client has is unique. Models are data (a versioned parameter set shipped with the app or referenced by the manifest), so one can be updated without touching OSP or pools.

## 6. Decision: what DR-1 selects now

DR-1 (O19, RFC 0002 §6) selects the **primary and fallback cover profiles** among V-M, V-D, V-T, H-R, H-D and Q, with C3 as an always-available slot. RFC 0002 §5 applies unchanged except for the following:

- The panel adds a **multimedia-tunnel classifier** in the style of Barradas et al. 2018.
- Benign controls include real browser WebRTC calls for V-*, browser HTTPS for H-*, and browser HTTP/3 for Q.
- O22 must be re-approved because the alternatives and panel changed.

## 7. Open questions

| ID | Question |
|---|---|
| O23 | Which cover models to ship first (browser release vs a domestic conferencing app), who maintains each model, and how quickly a model must follow upstream releases |
| O24 | Signaling for V-\*: how ICE credentials and DTLS fingerprints reach the client through the manifest and entitlement flow; whether a signaling-less media flow is a distinguisher, and whether to emit decoy signaling to a plausible service |
| O25 | Carriage reliability for V-M: model-native NACK/RTX only, or an additional OSP reliability layer; the E4 count for each |
| O26 | Shaper policy: when to use two-way vs viewer mode, padding cost on mobile, call-duration distribution, idle behavior |
| O27 | Fingerprint fidelity of Rust stacks (`str0m` DTLS backends, `boring` for TLS) against the chosen model; whether an external browser engine is needed |

**L18:** A cover caps throughput and shape at what its population does. V-M cannot carry bulk transfers at line rate without becoming distinguishable.

## 8. References

- hyperion-cs, *[Russia] Censor has a new method of blocking*, net4people/bbs#490 (Jun 2025) — https://github.com/net4people/bbs/issues/490
- Bocovich et al., *Snowflake, a censorship circumvention system using temporary WebRTC proxies*, USENIX Security 2024 — https://www.usenix.org/conference/usenixsecurity24/presentation/bocovich
- Barradas, Santos & Rodrigues, *Effective Detection of Multimedia Protocol Tunneling using Machine Learning*, USENIX Security 2018 — https://www.usenix.org/conference/usenixsecurity18/presentation/barradas
- Barradas, Santos, Rodrigues & Nunes, *Poking a Hole in the Wall: Efficient Censorship-Resistant Internet Communications by Parasitizing on WebRTC* (Protozoa), CCS 2020 [K]
- Houmansadr, Brubaker & Shmatikov, *The Parrot Is Dead: Observing Unobservable Network Communications*, IEEE S&P 2013 [K]
- Frolov & Wustrow, *The use of TLS in Censorship Circumvention*, NDSS 2019 — https://www.ndss-symposium.org/ndss-paper/the-use-of-tls-in-censorship-circumvention/
- Wu et al., *How the Great Firewall of China Detects and Blocks Fully Encrypted Traffic*, USENIX Security 2023 — https://www.usenix.org/conference/usenixsecurity23/presentation/wu-mingshi
- RFC 3711 (SRTP), RFC 8445 (ICE), RFC 8656 (TURN), RFC 9335 (cryptex) [K]
- `str0m` — https://crates.io/crates/str0m; `webrtc` — https://crates.io/crates/webrtc; `boring` — https://crates.io/crates/boring
