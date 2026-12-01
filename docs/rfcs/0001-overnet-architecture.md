# RFC 0001: Overnet — decentralized, crypto-only, exit-node VPN

| | |
|---|---|
| Status | Draft for review (architecture, specs and plan only) |
| Scope | Architecture and specification. This document does not authorize deployment or use of funds. |
| Repository state | Rust workspace with an `osp-core` crate. The crate contains transport-independent OSP frame and session types; pools, payments, transports and daemon integration remain proposed. |

## 0. How to read this document

Every statement is tagged so reviewers can tell what is binding from what is a proposal.

| Tag | Meaning |
|---|---|
| **R#** | **Requirement** from the user's brief, or a review direction relayed by the coordinator (marked in the text). Changing it needs the user's approval. |
| **A#** | **Assumption** made so work can proceed. Cheap to change, but the design leans on it. |
| **D#** | **Proposed v1 choice.** Replaceable without violating any R#. |
| **O#** | **Open / unsettled decision.** Listed in §13. |
| **L#** | **Limit or impossible case.** Stated honestly rather than designed away. |

Evidence tags: **[V]** checked against a source or computation for this RFC; **[K]** background knowledge, not re-verified; **[U]** unverified, needs a spike (§11).

The main unresolved decisions are the A/B transport choice (DR-1, §6.10), the chain and treasury custody (O1–O2), bond and observer parameters (O6, O16), and evaluation budgets (O22).

## 1. Summary and non-goals

Overnet is a network of **exit nodes only**. A client joins a **pool** (a cluster of nodes), and the pool sells access for crypto. Clients pay the pool, never a node. The pool's revenue is split among members **in the same asset, by verified uptime only**. Nodes may sit behind NAT. This RFC proposes a custom client↔exit protocol (**OSP**) for hostile networks, specifies its transport-independent semantics and compares two transport realizations (A and B, §6.4) **without selecting one**.

```mermaid
flowchart LR
  subgraph CD["Client device"]
    APP[Apps] --> CL["Overnet client<br/>proxy or TUN"]
  end
  WAL[Client wallet] -- "pay pool asset, memo = entitlement key" --> CHAIN[(Payment rail)]
  CL -- "OSP session over transport A or B (§6.4)" --> EX1[Exit A]
  CL -. failover .-> EX2[Exit B]
  subgraph POOL["Pool"]
    EX1 <-->|"gossip, probes, signing"| EX2
    EX1 <--> EX3[Exit C]
    EX2 <--> EX3
  end
  RLY["Optional relay<br/>any reachable member or community"] -.-> EX1
  DHT[(Address lookup)] -.-> CL
  CHAIN -- "verified by members" --> EX1
  EX1 --> NET[Destination]
```

**Non-goals (this RFC):** a complete implementation or deployment; token launches or custody of funds; a client UI; a NixOS module implementation (boundary only, §12); anonymity guarantees (L11, L12); guaranteed connectivity in any censored network (L3); custom cryptographic primitives (D8).

## 2. Requirements and assumptions

The requirements below capture the brief and subsequent review constraints. A1 records the interpretation of decentralization used throughout.

| ID | Requirement |
|---|---|
| R1 | Decentralized VPN whose only network role is the **exit node** (plus clients). No required dedicated coordinator or central server. |
| R2 | A node is "install an app on your computer". It must work **behind NAT** without a public IP, as far as physics allows (L1, L2). |
| R3 | Nodes form **pools** (clusters). **Only a pool receives client money**, never an individual node. |
| R4 | Access is **paid by default**; a **free pool** is also possible. |
| R5 | **Crypto only.** Clients pay in crypto; the service receives the **same asset**. No fiat, no card, no conversion step. |
| R6 | Pool revenue is shared among its members **by online time (uptime) only**. Traffic served, and which pool server a client used, do not matter. After admission, a member's share is a function of observer-verified uptime and nothing else: no probation, vesting, ramp or multiplier (review direction; §4.4, §7.4). |
| R7 | A pool offers the client **best effort** service (no throughput or availability SLA). |
| R8 | A client pays to use a pool and then gets to use an exit node: the session flow must be specified (§7.1). |
| R9 | **Rust.** |
| R10 | A NixOS module comes **later**; only its boundary is specified now (§12). |
| R11 | A **new custom client↔exit communication protocol**, "future proof" against national blocking (e.g. Iran, Russia, China). Interpreted per the coordinator's constraints: client-to-exit portion only; design only; transport-independent packet/session semantics kept separate from the underlying transports; **no guaranteed connectivity**; **no custom cryptography**. Two real alternatives, A (OSP over a standard secure transport) and B (a new packet/transport design over an established secure channel), are compared and not pre-selected (§6.4, review direction). |
| R12 | This phase delivers architecture, specs and a plan only. |
| R13 | **No fail-open.** No failure of transport, handshake, version, authentication or manifest verification may lead to unencrypted, unauthenticated or direct (non-tunnelled) traffic (review direction; §6.4.4). |
| R14 | **No downgrade.** A peer or on-path party cannot cause a weaker wire profile, channel version, OSP version or security level than the client's declared minimum (review direction; §6.4.4). |
| R15 | **No new charge.** Failed handshakes, retries, transport switches, resumption and exit failover never create a payment or consume entitlement; payment happens only on an explicit user action (review direction; §6.4.4, §7.1). |
| R16 | **Explicit failure semantics.** Invalid-version and authentication failures have specified, distinct, observable outcomes on both sides (review direction; §6.4.4). |

| ID | Assumption |
|---|---|
| A1 | No dedicated coordinator is required; members may perform coordination functions. |
| A2 | One asset per pool. A stable-value asset is preferred to avoid price volatility between sale and payout. A different asset means a different pool. |
| A3 | A single **EVM-class rail** with block timestamps and finality of minutes is used for pool treasury, pass purchases and payout claims. The chain is **not chosen** (O1); the design hides it behind a `PaymentRail` boundary (§7.2). |
| A4 | Safety needs fewer than `t` colluding members (§4.1). Observer verdict guarantees hold for a colluding observer fraction `f ≲ 0.2` (§8.3). |
| A5 | Pools have 10–64 members; sampled probing and gossip are feasible at that size. |
| A6 | Most members are home machines behind consumer NAT; a minority have a public IP or IPv6 reachability [K]. |
| A7 | Clients obtain the app and a pool invite out of band; app stores may be blocked in some countries [V: Iran, §14]. |
| A8 | A client can make the on-chain payment from some network path (purchase from inside a censored network is unsolved: O12). |
| A9 | A future finalized block hash, unavailable when a slot opens, is unpredictable enough for observer assignment despite proposer bias. |
| A10 | Exit operators accept legal/abuse exposure as exit operators do today. The RFC does not solve this (O13). |
| A11 | Observer errors are independent. Correlated regional outages are **not** modelled [U]. |
| A12 | An observer can reach a live node whenever a client can. A node reachable from abroad but not from inside a censoring network, or vice versa, is mis-scored. |
| A13 | Probes are not trivially distinguishable from client traffic (O9). A node that behaves well only for probes is the main unsolved gaming vector. |

## 3. Architecture overview

### 3.1 Roles and trust

There are two network roles (client, exit member). Everything else is a **function that members perform** or an **external dependency**, which is how R1 is met.

| Role / function | Held by | Trusted for | Not trusted for | If it fails |
|---|---|---|---|---|
| Client | End user | Its own keys; pays | Honest use (can share entitlement, L14) | Only that user is affected |
| Exit member | Node operator | Forwarding bytes; running probes honestly | Confidentiality of unencrypted traffic; honest uptime claims | Its uptime slots are lost; clients fail over |
| Pool (collective) | ≥ `t` of `n` members | Treasury custody; issuing entitlements; ratifying epoch results | Anything if ≥ `t` collude (L7) | Pool stalls if `n−t+1` are unreachable; funds at risk if `t` collude |
| Issuer | *Any* member, per request | Nothing alone: a pass needs `t` co-signatures | — | Client asks another member |
| Observer | Members sampled per slot (§8) | A quorum, not any single observer | A single observer | Missing reports bias toward "down" |
| Report collector | Rotating member (hash-selected) | Nothing: output is recomputable by anyone holding the reports | Correctness | Next collector takes over |
| Relay (optional) | Any reachable member or community volunteer | Forwarding encrypted bytes [V: iroh relays see only encrypted traffic] | Metadata privacy (sees who talks to whom, volume) | Direct paths and other relays still work if present (L1, L2) |
| Payment rail / RPC | External | Ordering, finality, custody contract | Availability or censorship resistance everywhere (L5) | Purchases and claims pause; existing sessions continue |
| Address lookup (DHT/DNS) | External, decentralized (pkarr/Mainline [V: pkarr README]) | Mapping node ID to current addresses | Availability from censored networks [U] | Fall back to addresses in invite and manifests |

**Residual centralization surfaces** (honest list; none is a *required dedicated coordinator*, but all are shared dependencies):

| Surface | Risk | Mitigation (D) |
|---|---|---|
| Chain / RPC providers | Blockable, can censor | Members use their own light client or any provider; clients need chain access only to pay (A8) |
| DHT bootstrap nodes | Blockable | Invite and manifests carry direct address hints (D4, §5.2) |
| Relays | Metadata visibility, capacity | Many relay operators; no fixed list in the protocol; encrypted end to end |
| Invite and app distribution | Single websites can be blocked | Invites are self-contained blobs (QR, text); distribution is plural (A7) |
| Pool directory (market discovery) | Would become a coordinator | Not in v1 (O11) |

### 3.2 Non-binding component layout

The repository currently implements the OSP core types and session lifecycle. The remaining boundaries are proposals, not integrated components.

| Component | Purpose | I/O? |
|---|---|---|
| `overnet-pool` | Membership state, epoch accounting, verdict aggregation, payout math | No |
| `osp-core` | OSP session and frame semantics (§6.2, §6.3), identical under A and B | No |
| `overnet-transport-*` | Transport realizations: under A, bindings to iroh/QUIC, TLS/TCP and a plug-in slot; under B, a packet/transport crate. Which exists depends on DR-1 (§6.10) | Yes |
| `overnet-rail` | `PaymentRail` trait and the chosen chain adapter | Yes |
| `overnetd` | Node daemon: exit, probes, gossip, signing | Yes |
| `overnet-client` | Local proxy first; TUN client later (O18) | Yes |

## 4. Pools

### 4.1 Definition and parameters (R3)

A **pool** is identified by `pool_id` = a threshold group public key (D3). It has: a member set; a **manifest** (member node IDs, parameters, epoch, signed by the pool key, with expiry ≤ 7 days to bound rollback); a **treasury** on the rail; a paid/free flag; one asset (A2).

| Parameter | v1 default | Note |
|---|---|---|
| `n`, `n_min`, `n_max` | 10–64 | A5; at least 10 members are needed to select 8 distinct observers while excluding the target |
| Threshold `t` | `⌊2n/3⌋+1` | O16: safety vs liveness with churning NAT'd members |
| Epoch / slot | 24 h = 288 slots of 5 min | Slot index derived from the chain clock (§8.2), not local clocks |
| Observers `k`, verdict threshold `θ`, attempts `m` | 8, 5, 3 | D9; §8.3 |
| Pre-admission observation | ≥ 3 epochs, **unpaid** | §4.4; a gate, not a payout rule |
| Bond | O6 | Pool asset, locked while a member; never netted against payouts (§4.4, §7.4) |
| Admission cap | ≤ `max(1, ⌊0.05·n⌋)` per epoch | D11 |
| Diversity cap | ≤ 20% of members per ASN, 1 member per public IP | D11; L6 |
| Min publicly reachable members | ≥ 3 (D5 reachability policy) | §5.3 |

### 4.2 Paid and free pools

| | Paid pool (R4 default) | Free pool (R4) |
|---|---|---|
| Access | Entitlement certificate (§7.1) bought with the pool asset | Self-generated key, no payment |
| Revenue | Passes accrue to the treasury and are shared by uptime (§7.4) | None. Optional donations go to a treasury and use the same accrual rules (D14) |
| Limits | Best effort (R7). No refunds or SLA | Per-key and per-IP rate caps; each member also applies local capacity limits; best effort |
| Enumeration | Cost per identity deters mass enumeration (a cost argument, not a proof) | Anyone can enumerate subsets (L13) |
| Admission of members | Same rules | Same rules; no bond-backed revenue, so weaker Sybil incentives but also weaker accountability |

### 4.3 Lifecycle and keys

1. **Genesis.** Founders run a DKG (FROST, RFC 9591 [V: FROST README]) to create the group key, then create the treasury on the rail.
2. **Operation.** Epochs repeat: collect verdicts, ratify results, publish payout root (§7.4).
3. **Membership change.** Join/eject needs a `t`-of-`n` vote. The pool key should stay stable across changes, which needs share refresh/resharing. `frost-core` documents DKG and refresh [V]; **resharing to a changed member set was not verified** (O7).
4. **Exit/removal.** Voluntary exit after notice; a member with zero verified slots for 30 consecutive epochs is auto-pruned, bond returned (D11).

**Key separation (D1, D3):** node identity Ed25519 (iroh EndpointId [V]); per-member settlement key for the rail; pool group key (FROST-Ed25519) for entitlements and manifests. Settlement keys are never shared with the node's network identity.

**FROST coordinator caveat:** a FROST signing session has a coordinator that relays rounds. Here it is *any member for that one request* and can only cause denial of service, not forge signatures. It is a function, not a role (R1) [K].

### 4.4 Admission

| Step | Rule |
|---|---|
| 1. Join request | Node ID, settlement address, bond transaction reference |
| 2. Observation first | The candidate is probed like a member for ≥ 3 epochs **before** any vote. These epochs are **unpaid**: a candidate is not a member and holds no share |
| 3. Vote | `t`-of-`n` signatures; caps and diversity rules (§4.1) checked by every voter |
| 4. Activation | Membership takes effect at the next epoch boundary after ratification. **From that epoch on, payout is strictly by observed uptime (§7.4).** There is no probation weight, ramp, multiplier, escrow or delayed share. Admission is the only gate; it is applied *before* membership, never as a modifier of a member's share |
| Bond | Locked at join, returned on exit. It may be slashed only for a *provable fault* (e.g. equivocation, key compromise); the slash is taken from the bond and never from, or as an adjustment to, payouts. Size and slashing conditions are O6 |

## 5. Discovery, bootstrap and NAT reachability

### 5.1 Reachable peer vs required dedicated coordinator

| Term | Definition | Allowed under R1? |
|---|---|---|
| **Reachable peer** | An ordinary member that happens to accept inbound connections (public IPv4/IPv6, router-mapped port via UPnP/NAT-PMP/PCP, or easy NAT). It may *volunteer* relay and rendezvous service. It earns by uptime like anyone else. | Yes |
| **Relay (volunteer)** | A reachable peer (or any third party) forwarding encrypted bytes when hole punching fails. Replaceable; not named in the protocol. | Yes (optional infrastructure) |
| **Required dedicated coordinator** | A fixed always-on service without which the network cannot function (central tracker, signalling server, account database, mandatory relay). | **No** |

The protocol must never name or hard-code such a service (R1). The v1 software MAY ship **editable default relay and bootstrap hints** (public DHT bootstrap nodes, community relays) for convenience; they are configuration, not protocol dependencies (D4). Whether shipped defaults erode R1 in practice is O11.

### 5.2 Discovery and bootstrap (D4)

1. **Invite blob** (out of band): `pool_id`, a manifest hash, a few member node IDs with optional address/relay hints, transport hints (listed transports under A, wire profiles under B; §6.4.4), and a version.
2. **Resolve members** by node ID using iroh address lookup (pkarr signed records over the Mainline DHT [V: iroh docs, pkarr README]), or use the hints. Lookup is pluggable [V].
3. **First contact** returns a **subset manifest** (D12): ~8 members chosen per client, with Merkle inclusion proofs to the signed manifest root. The client verifies against `pool_id` without chain access.
4. **Refresh**: any member can supply a newer subset manifest in-band. A client whose hints are all stale and whose DHT is blocked is stranded (O11).

### 5.3 NAT reachability with exit-node-only software (R2, A6)

[V] Tailscale's NAT-traversal write-up distinguishes easy vs hard (endpoint-dependent) NAT, notes that hard+hard is unreliable without a relay, and covers CGNAT. [U] Success rates were **not measured** here; Phase 1 measures them (§11).

| Exit side | Client side | Expected path | Needs a reachable peer? |
|---|---|---|---|
| Public IP / IPv6 / UPnP-mapped | any | Direct | No |
| Easy NAT | Easy NAT | Hole punch; signalling via any already-connected peer or relay | Yes, for signalling |
| Easy NAT | Hard NAT | Hole punch often possible with port-spraying tricks [V: Tailscale] | Yes, signalling |
| Hard NAT | Hard NAT | Usually **relayed** [V] | Yes, a relay |
| CGNAT, no mapping | any | Behaves as NAT type of the carrier-grade device; often hard | Yes |
| UDP blocked (either side) | any | TCP-based transport (A over C2, or a TCP wire profile of B); TCP simultaneous open is unreliable [K] | Yes, a TCP-reachable relay |
| **No reachable peer in the pool and no volunteer relay** | any | **Impossible** | — (L1, L2) |

- **L1 (impossible):** hard NAT on both ends with no relay.
- **L2 (impossible):** a pool whose members are all outbound-only, with no reachable bootstrap peer and no volunteer relay. Someone must be dialable.
- **L3 (impossible):** networks that allow only an allow-list of destinations, or total shutdown (mobile-network outages were reported in Iran in 2022 [V: OONI et al.]; their extent is not characterized here). OSP cannot create connectivity that does not exist.

**D5 reachability policy:** a pool should maintain ≥ 3 publicly reachable members (public IP, IPv6, or mapped port) as built-in rendezvous/relay capacity, and members should enable port mapping (iroh has a `portmapper` feature [V]). Relay bandwidth is **not paid** by the uptime-only rule (R6); O10 asks whether this is sustainable.

## 6. Client↔exit protocol (OSP)

### 6.1 Scope and stance

R11 asks for a new custom client↔exit protocol that holds up under national blocking. The available evidence cuts both ways, so **this RFC does not select a realization**. It specifies what is common, defines two real alternatives (§6.4), specifies matched tests (§6.9), and records the decision procedure (§6.10).

Published studies show that both standard-protocol fingerprints and custom encrypted traffic can be classified or blocked (§14). They concern other tools: **A and B have not been measured**, so the transport choice must follow the lab evaluation in §6.9 rather than an assumed censorship guarantee.

**Settled regardless of A or B:**

- The transport-independent session and frame semantics (§6.3).
- No custom cryptography (D8, §6.6).
- The rules in §6.4.4 (R13–R16) and the recovery rules in §6.8.
- "Future-proof" means *agility and measured evidence*, not invisibility or guaranteed connectivity (L3).

**Unsettled:** whether the transport and wire image below the semantics are a standard stack (A) or a new design (B), and which version of each, if either, meets the budgets in §6.9.

### 6.2 Layers

| Layer | Responsibility | Differs between A and B? |
|---|---|---|
| **Session & frame semantics (OSP core)** | Session identity, streams, datagrams, flow control, keepalive, padding frames, rekey, resumption, graceful drain, anti-replay, capability negotiation. A *frame* is a logical packet, independent of how a transport packetizes it | **No.** Same in A and B |
| **Secure channel** | Confidentiality, integrity, forward secrecy, exit authentication by member key, client authentication by entitlement, channel binding, replay protection | Always an *established* construction (D8); the packing and binding differ (O3) |
| **Transport** | Reliability, ordering, loss recovery, congestion control, multiplexing, path and NAT handling, and the outer wire image | **Yes: this is the A/B variable.** A reuses existing transports; B is designed by Overnet |

### 6.3 Session and packet semantics (R, transport-independent)

| Element | Specification |
|---|---|
| Session | `SessionID` (128-bit random, created inside the secure channel). Bound to the exit key and the client's entitlement key. The *session and entitlement* survive a transport change to the same exit via a resumption ticket issued inside the channel. **Streams do not survive unless stream recovery (RM1, §6.8) is in force** |
| Streams | Reliable ordered bidirectional; one per proxied TCP connection. `OPEN(target)` where target is a hostname:port or IP:port. **Name resolution happens on the exit** (no client DNS leak). Under RM1 each stream also has byte offsets and acks (§6.8) |
| Datagrams | Unreliable, for UDP flows; `flow_id` per UDP association; max size negotiated per path (PMTU is O-level: [U]). Never recovered across a transport change |
| Control | `PING/KEEPALIVE`, `PADDING`, `PATH_PROBE`, `DRAIN/GOAWAY`, `REKEY`, `RENEW_ENTITLEMENT` (delivers a certificate for a payment the user already made; it never triggers a payment, R15), `MANIFEST_DELTA`, `TRANSPORT_HINT`, `VERSION_UNSUPPORTED`, `AUTH_FAILED` (§6.4.4) |
| Flow control | Per-stream and per-session credit, so one stream cannot starve others |
| Negotiation | Three separate version domains (§6.4.4): the wire/transport profile is fixed **before** connecting from the signed manifest; the secure-channel version is fixed by that profile; OSP version and capabilities are exchanged **inside** the secure channel, bound to the handshake transcript. No fixed magic bytes, ports or plaintext version fields at the OSP layer; unknown extensions are ignored (GREASE-style) [K] |
| Padding | `PADDING` frames and a pluggable shaping policy per transport; v1 policy is conservative. Traffic-analysis resistance is **not** claimed (L12) |
| Anti-replay | Entitlement validity window plus handshake freshness and per-session packet numbers; replayed handshakes are rejected |
| Mode | `MASQUE`-like proxy semantics (TCP connect and UDP associate) at the application layer; no raw IP packets in v1 |

### 6.4 Alternatives A and B (neither selected; see §6.10)

#### 6.4.1 Definitions

| | **A: Overnet over a standard secure transport** | **B: a new packet/transport design over an established secure channel** |
|---|---|---|
| What Overnet writes | The OSP core (§6.3) only: sessions, streams, frames, entitlement, resumption | The OSP core **plus** a new packet format, connection IDs, loss detection and retransmission, congestion control, pacing, path validation and migration, and the wire image |
| What it reuses | A complete transport: QUIC with TLS 1.3, or TLS 1.3 over TCP with a multiplexer. Packetization, loss recovery, congestion control, the secure channel and normally the wire image all come with it | Only an established **handshake and AEAD** (a Noise pattern via `snow`, or the TLS 1.3 handshake and packet-protection keys via rustls's `quic` module). **No transport is reused** |
| Owner of the wire image | The standard stack (and its library fingerprint) | Overnet |
| Owner of loss recovery | The transport | Overnet |
| Reached by | Choosing transports from a list (C1 iroh/QUIC, C2 TLS 1.3/TCP, C3 third-party plug-in slot) | Designing and specifying packets |

**B is not a second plug-in for A.** A plug-in transport (C3) carries opaque bytes beneath A's session layer, so it inherits A's framing, reliability and loss recovery. B replaces exactly the layer that A takes as given. A design with a custom secure channel is excluded by D8 and is neither A nor B.

B is a family. The two members that must be tested separately are **B-1, unshaped** (high-entropy, no deliberate resemblance to anything) and **B-2, shaped** (deliberately resembling a named protocol, with someone maintaining the resemblance). Evidence says B-1 can fall into a blocked class [V: Wu et al. 2023] and B-2 re-opens the imitation-distinguishability problem [V: Frolov & Wustrow 2019]; neither result was measured on Overnet.

#### 6.4.2 Alternative A: Overnet over a standard secure transport

**Connection sequence**

| # | Step | Decided before connecting, or inside the channel? | What an on-path observer sees |
|---|---|---|---|
| 1 | Client reads the signed manifest: exit key, endpoint hints, listed transports, minimum OSP version | **Before connecting** (preconnection bootstrap: invite and manifest, §5.2) | Nothing on this path, unless the manifest is fetched over a watched path |
| 2 | Choose a transport from the manifest list; start the next after a stagger if there is no answer ("happy eyeballs"); remember the last working one locally | Before connecting | UDP to the exit (or relay) IP, then possibly TCP to port 443 |
| 3 | Transport handshake: QUIC Initial carrying a TLS 1.3 ClientHello (C1) or a TLS ClientHello over TCP (C2). The exit is authenticated by its Ed25519 key | Before OSP: the transport's own QUIC/TLS version negotiation, accepted only at or above the manifest minimum | ClientHello with the library's fingerprint, SNI and ALPN as configured; QUIC Initial protection keys derive from public values, so Initial contents are readable on path [K]; certificate visible for TLS 1.2 only, not for 1.3 [K] |
| 4 | Inside the channel the client sends the OSP hello: supported OSP versions, capabilities and the entitlement certificate, bound to the handshake transcript (binding: O3) | **Inside the channel** | Encrypted; sizes and timing only |
| 5 | The exit checks the certificate signature (pool key), validity window, pool id and replay, then answers `SESSION_OK` (chosen version, `SessionID`, resumption ticket) or a failure frame (§6.4.4) | Inside | Encrypted |
| 6 | Streams and datagrams run on the transport's own loss recovery and congestion control | Inside | Encrypted traffic with the transport's standard packet shape |

**Failure sequences**

| Failure | What happens | Charge |
|---|---|---|
| UDP/QUIC blocked (C1) | Handshake times out; next manifest transport (C2) starts after the stagger. No OSP state was created | None |
| TCP reset or TLS failure (C2) | Next transport or next exit; the failure is recorded locally as endpoint evidence only | None |
| Authenticated, OSP version unsupported | `VERSION_UNSUPPORTED` inside the channel, then close (§6.4.4) | None |
| Entitlement invalid, expired, wrong pool or replayed | `AUTH_FAILED` inside the channel, then close (§6.4.4) | None |
| Transport connection lost mid-session | Same-exit recovery or different-exit failover per §6.8 | None |

**Rust and library responsibilities**

| Part | Library | Scope |
|---|---|---|
| QUIC, loss recovery, congestion control, hole punching, relay fallback, dial-by-key | `iroh` for C1 [V: docs]; customizing the ClientHello, ALPN, certificate or relay behavior is [U] | Reused; Overnet does not own it |
| TLS 1.3 over TCP | `rustls` [V: 0.23.46] and a stream multiplexer (§10) for C2 | Reused |
| Third-party plug-in transport | Overnet trait or external process (C3) | Interface only |
| OSP core: frames, sessions, entitlement check, resumption, RM1 buffers if chosen, padding policy | **Overnet** | The only new protocol code under A |

**Costs and limitations (A)**

- The wire image is the standard stack's. QUIC Initial and ClientHello fingerprints are visible, and censors are reported to parse QUIC SNI [K]. Iran blocked HTTP/3 and QUIC almost entirely in Sep 2022 [V], so C1 alone can fail wholesale.
- rustls's ClientHello differs from browsers [K]. Self-signed or raw-public-key certificates are anomalous against ordinary web servers [K]. A real website in front is not available to NAT'd members (O5).
- The responder answers any prober unless special handling is added (O4); the handling is unverified [U].
- Changing the fingerprint depends on what the chosen libraries expose, and `iroh`'s custom-transport interface is marked unstable [K].
- Reused: NAT traversal, loss recovery, congestion control and review history, so the new-protocol review surface is the smallest of the two and R2 is the cheapest to meet.
- C2 carries UDP flows inside a TCP stream, with head-of-line blocking (L15). CDN-fronted or domain-fronted transports need dedicated infrastructure (conflicts with R1) and are not considered.

#### 6.4.3 Alternative B: a new packet/transport design over an established secure channel

**Connection sequence**

| # | Step | Decided before connecting, or inside the channel? | What an on-path observer sees |
|---|---|---|---|
| 1 | Client reads the signed manifest: exit key, endpoint hints, the **wire profile(s)** active for this exit, minimum OSP version | **Before connecting.** The wire profile cannot be negotiated on the wire: the exit must parse the very first packet before it can trust anyone (O21) | Nothing on this path |
| 2 | Client sends the first flight in the profile's format: connection ID plus the first handshake message (a Noise pattern in which the exit's key is known from the manifest, or a TLS 1.3 handshake without TLS records) | Before the channel exists | A UDP (or TCP) flow with no SNI, ALPN or certificate; first-packet length and entropy set by the profile |
| 3 | The exit answers **only** if the first flight authenticates. Unknown profile, garbage or replay gets silence (at most up to two active profiles are trial-processed per packet, a cost recorded in O21) | Before the channel | Silence to probes. Silence is itself distinguishable from ordinary servers [K] |
| 4 | Handshake completes. The client sends the OSP hello (versions, capabilities, entitlement certificate) bound to the transcript | **Inside the channel** | Encrypted; sizes and timing only |
| 5 | The exit checks the certificate as in A and answers `SESSION_OK` or a failure frame (§6.4.4) | Inside | Encrypted |
| 6 | Data flows in Overnet packets: per-packet numbers as AEAD nonces, an anti-replay window, acknowledgments, retransmission, congestion control, pacing, and path validation on address change (modeled on QUIC [K]) | Inside | Overnet's own packet-size and timing shape |

**Failure sequences**

| Failure | What happens | Charge |
|---|---|---|
| Unknown wire profile or malformed first flight | Exit stays silent. The client sees a timeout, which looks identical to blocking, and moves to the next manifest entry. A timeout is **never** a reason to try a weaker profile (R14) | None |
| Handshake replay or stale timestamp | Silent drop (replay cache and freshness window) | None |
| Authenticated, OSP version unsupported / entitlement invalid | Same in-channel frames as A (§6.4.4) | None |
| Packet loss | Overnet's retransmission and backoff; persistent black hole leads to the same-exit or different-exit rules of §6.8 | None |
| NAT rebinding or address change | Same connection ID from a new address triggers path validation; the old path is not trusted until validated [K] | None |

**Rust and library responsibilities**

| Part | Library | Scope |
|---|---|---|
| Handshake and AEAD | `snow` [V: 0.10.3] with its `StatelessTransportState`, whose `write_message` takes an explicit `nonce: u64` [V: docs.rs]. Alternatively `rustls::quic` keys and header-protection keys [V: module exists]. Fitness for datagram use outside their intended setting is [U] | Established primitives only (D8). **Replay window and nonce-reuse discipline are Overnet's** |
| Sockets, pacing, buffers | `tokio`, `socket2` [V: 0.6.5], `bytes` [V: 1.12.2] | Plumbing only |
| Loss detection, congestion control, packet pacing, PMTU | **Overnet**, either written or adapted from a QUIC implementation (`quinn-proto` [V: 0.11.19], `noq-proto` [V: 1.5.0]). Extracting a transport state machine from those crates is not a documented use [U] | The largest new code under B |
| NAT traversal and relaying of B's packets | **Overnet.** Whether `iroh`'s hole-punching and relay can carry non-iroh packets is [U]; if not, B needs its own, or reachable members as relays (§5.3) | Affects R2 directly |
| OSP core | **Overnet**, shared with A | Same code as A |

**Costs and limitations (B)**

- Overnet owns every new protocol component, so the review surface (packet format, state machines, loss and congestion control, nonce schedule, replay handling) is largest, and the design needs external review (Phase 5).
- Benefits are possible, not demonstrated: no ClientHello, SNI or library fingerprint; a probe-silent responder by construction; the wire image can change without touching the OSP core.
- The wire profile must be distributed before connecting, so every profile change reaches clients through the manifest (O21).
- B-1 may be classified as a "fully encrypted" flow [V]. B-2 needs a named model, plus someone who tracks it as the model changes (O21).
- Silence to probes and the lack of any standard-looking behavior may itself be a signal [K]; this is measured in §6.9 rather than assumed.

#### 6.4.4 Rules common to A and B (R13–R16)

**Three separate version domains**

| Domain | Where it is decided | Mechanism | Downgrade control |
|---|---|---|---|
| 1. Wire/transport profile (A: which transport and its own QUIC/TLS version; B: wire profile id) | **Before connecting**, from the pool-signed manifest | Not negotiable on the wire. In B the first packet must already be parseable, so it cannot be learned inside the channel | The manifest is signed; the client enforces `min_wire_profile`; transport-level version negotiation is accepted only at or above the minimum and is authenticated by the channel transcript [K] |
| 2. Secure-channel version and suite | Fixed by the wire profile | One suite per profile in v1; no negotiation outside the handshake transcript | Nothing to negotiate means nothing to downgrade |
| 3. OSP version and capabilities | **Inside** the channel | OSP hello and reply bound to the transcript | `min_osp_version` from the manifest; an unauthenticated party cannot alter it |

**Explicit failure semantics (R16)**

| Condition | Exit does | Client does | Charge (R15) |
|---|---|---|---|
| Unknown wire profile, malformed or replayed first flight (before authentication) | No OSP reply. A: the transport's own benign default. B: silent drop | Timeout, then the next manifest entry. Not reported to the user as a version error | None |
| Secure-channel handshake fails (bad signature, wrong exit key) | Closes | Abandons that exit. **Never** accepts an unauthenticated exit | None |
| Authenticated, OSP version unsupported | `VERSION_UNSUPPORTED{supported[]}` inside the channel, then close | Picks the highest mutual version at or above `min_osp_version` and reconnects once. If none exists: stops and shows "update required" | None |
| Entitlement invalid, expired, wrong pool or replayed | `AUTH_FAILED{coarse_code}` inside the channel, then close; no stream is processed | Hard failure for that exit and certificate: no retry with the same certificate. Surfaces "renew or wrong pool" and **never auto-pays** | None |
| Every manifest entry has failed | n/a | Closed state | None |

Failure codes stay coarse so they do not serve as a probing oracle (O4).

**Rules**

- **R13, no fail-open.** Every failure ends in either a different *authenticated* session or a closed state. In TUN mode the kill switch stays engaged; in proxy mode the local connection is refused. Never direct egress, never an unauthenticated exit, never cleartext.
- **R14, no downgrade.** The client holds `min_wire_profile`, `min_osp_version` and `min_channel_suite` from the signed manifest. Fallback is only among manifest-listed transports that meet those minimums, and the user can see which one is active. An exit, relay or on-path party can cause a *failure* but not a weaker session. A timeout never selects a weaker option.
- **R15, no new charge.** Payment happens only on an explicit user action in the wallet flow (§7.1). The entitlement certificate is issued from the on-chain payment and is *presented*, not *spent* (D15). Handshake failures, retries, transport switches, resumption and failover re-present the same certificate at no cost. `RENEW_ENTITLEMENT` only delivers a certificate for a payment already made. Nothing an exit sends can trigger a payment.
- **R16, explicit failure.** The frames and client behaviors in the table above are normative for both alternatives.

### 6.5 Censorship threat model

| Threat | What the design does | Limit |
|---|---|---|
| IP/port blocking | Many exits; per-client **subsets** (D12); relays as a second address surface | A censor posing as a paying client can enumerate its subset over time; **exit-node-only networks are IP-enumerable** (L4) |
| DPI / entropy / fingerprint | A: standard stacks on the wire, with fingerprint exposure of C1/C2; B: Overnet-defined wire image. Either way keep **agility** (replace the transport or wire profile, not the semantics) | A: mimicry is hard to keep distinguishable-free [V], rustls ClientHello differs from browsers [K] (O5). B-1 may fall in the blocked "fully encrypted" class [V]; B-2 inherits the imitation problem [V]. Decided by measurement, not argument (§6.9) |
| Active probing | An exit must stay silent or benign unless the first message proves a valid entitlement (design goal derived from R11; mechanism O4) [V: Alice et al. 2020 show the GFW probes servers] | A: QUIC and TLS responders reveal themselves unless handled specially [U]. B: silence by construction, itself possibly a signal [K] |
| Blocking dependencies (DHT, chain RPC, relays, app stores) | Invite-embedded hints; plural relays; offline entitlement | Payment from inside a censored network (O12); L5 |
| Throttling / shutdown / whitelist networks | Multiple transports or profiles | **L3: nothing to be done** |
| Traffic analysis / timing | Optional padding hooks | **L12** |
| Client leaks | **Fail-closed** by default in TUN mode (kill switch); IPv6 and DNS handled; routing-table attacks considered [V: Xue et al. 2023 found most tested VPN clients leaked in some attack] | Needs platform-specific testing (Phase 2) |

### 6.6 Crypto policy (D8)

No new primitives, no novel handshakes, under either alternative. The secure channel must be an existing, reviewed construction: QUIC-TLS 1.3 for A over C1, TLS 1.3 (rustls) for A over C2, and for B a standard Noise pattern (`snow`) or the TLS 1.3 handshake with its packet-protection keys (rustls `quic`). B's *packet protocol* is new even though its cryptography is not; its nonce schedule and replay handling are therefore in scope for external review. The exact construction and its channel binding to the entitlement are O3. Any change goes through external review (Phase 5).

### 6.7 Privacy (what each party sees)

| Party | Sees |
|---|---|
| Exit | Client IP (or relay IP), destination, and unencrypted payload |
| Relay | Both endpoints' IPs, volume and timing, encrypted payload [V] |
| On-path observer | Endpoint IPs, volume, timing, and whatever the pre-authentication wire image exposes (A: ClientHello/Initial fields; B: first-packet size and entropy; §6.4.2, §6.4.3) |
| Observer/other members | The probed node's reachable address; probes show them nothing about clients |
| Chain | The payer address, the entitlement public key (memo), amounts |
| Exit **and chain together** | Can link a session to a payer address through the entitlement key. **Accepted in v1 and disclosed** (D15). Unlinkable credentials are O17 (`blind-rsa-signatures` exists [V], but threshold-blind issuance is not designed) |

v1 is **single hop**: the exit sees both who you are and where you go (L11). Multi-hop is O14. Software defaults should not log per-flow data; this cannot be enforced on a member's machine (L11).

### 6.8 Failure, recovery and failover

Two recovery modes exist. Which one v1 offers is O20; **no stream-survival claim is made for either until it is chosen and tested (§6.9, E2)**.

| Mode | What survives a transport change to the same exit | Cost |
|---|---|---|
| **RM0: session resume only** | The session and the entitlement. **Every open stream and UDP flow is reset.** Applications reconnect | Simplest; nothing extra to hold |
| **RM1: stream recovery** | Streams too, **only if** every stream has explicit byte offsets and cumulative acks, both ends keep bounded retransmit buffers, and the exit keeps the session and its destination connections for a hold time `T_hold` (proposed 30 s; O20). Unacked data is resent after resume | Memory per session; limited to the exit process and its destination sockets surviving; more state to specify and test |

Without RM1's explicit state, nothing in OSP may promise that a stream survives a transport change (L16). Datagram (UDP) flows are never recovered in either mode.

| Event | Same exit or different exit | Outcome |
|---|---|---|
| Transport connection fails, exit alive (A: C1 to C2; B: new wire profile or path) | **Same exit** | Reconnect with the resumption ticket. RM0: streams reset. RM1: streams resume if within `T_hold` and buffers did not overflow, otherwise reset |
| Path change within one transport connection (Wi-Fi to LTE) | **Same exit** | A over QUIC (C1): migration inside one QUIC connection keeps streams natively [K; verify in §6.9]. A over TCP (C2): the TCP connection ends, so see the row above. B: connection-ID migration with path validation is Overnet's to build |
| Exit process, host or path down | **Different exit** | New session on the next subset member using the same entitlement certificate, at no charge (R15). **All in-flight TCP connections and UDP flows are lost** because the new exit has a different source IP and no destination state (L9). No survival promise in RM0 or RM1 |
| Entitlement expires mid-session | Either | Session ends at expiry or its next rekey with `AUTH_FAILED(expired)`; the client asks the user to renew and **never auto-pays** (R15) |
| Detection | n/a | Missed keepalives (default about 15 s, tunable, O16) |
| All exits unreachable | n/a | Closed state (R13); refresh the subset via hints |

**Interruption is measured, not assumed.** Failover interruption is the time from the last application byte received before the fault to the first byte received after it on a resumed or new stream. §6.9 also reports the fraction of streams preserved and the fraction reset.

### 6.9 Matched evaluation and decision rule

Compare A/C1, A/C2, B-1 and B-2 in a lab against ordinary traffic controls. Hold endpoints, workloads and network conditions constant; predeclare the classifier panel, sample size, held-out data and analysis before testing (O22). Report detection and false-positive rates with confidence intervals, plus handshake success, interruption, stream recovery and goodput under injected faults. Do not test against live censored networks.

**Proposed budgets (O22; approve before testing):**

| ID | Budget |
|---|---|
| E1 | Detection upper 95% confidence bound ≤ 10% at false-positive rate ≤ 1% for each predeclared classifier |
| E2 | Same-exit interruption p95 ≤ 5 s and p99 ≤ 15 s; different-exit p95 ≤ 10 s; handshake success ≥ 99% clean and ≥ 95% at 5% loss / 150 ms RTT; full stream preservation within `T_hold` if RM1 is claimed |
| E3 | Median clean-link goodput ≥ 75% of the direct lab path |
| E4 | Report the number of new protocol elements requiring external review |

An alternative is eligible only if it meets E1–E3 for every workload. If only one is eligible, select it. If both are eligible, prefer the one with detection at least five percentage points lower; otherwise prefer the smaller E4 review surface. If neither qualifies, select neither and leave R11 open. Do not relax budgets after seeing results. Passing this lab evaluation is not evidence of resistance to real or adaptive censors (L3, L17).

### 6.10 Decision record DR-1 (O19): client↔exit transport alternative

| Field | Content |
|---|---|
| Status | **Undecided.** This RFC selects neither A nor B |
| Question | Is the OSP transport realized as A (standard secure transport: C1 and/or C2) or as B (new packet/transport design over an established channel: B-1 or B-2)? |
| Decision procedure | §6.9: predeclared budgets E1–E4 and the eligibility/tie-break rule |
| Decision owner | Reviewers, on the Phase 2 results |
| Already fixed under both | Semantics (§6.3), no custom cryptography (D8), R13 no fail-open, R14 no downgrade, R15 no new charge, R16 explicit failure (§6.4.4), recovery rules (§6.8) |
| Effect on the rest of the design | Pools, payments, entitlements and uptime payouts (§4, §7) do not change. The manifest lists transports (A) or wire profiles (B) |
| Consequence if A | iroh-based C1 and rustls-based C2 are built; B is dropped or kept as research |
| Consequence if B | A transport and NAT-traversal design must be specified and externally reviewed before any build; `iroh` remains for the pool control plane (D2) |
| Consequence if neither | R11 stays open; honest statement that no tested design meets the budgets |

**Evidence still needed:** lab results; A's transport customization and unauthenticated-probe behavior; B's packet, loss-recovery and NAT-traversal design; secure-channel binding (O3); and external review capacity. Sign off on the budgets and test methodology before Phase 2 (O22).

## 7. Payments

### 7.1 Session flow (R8)

```mermaid
sequenceDiagram
  participant C as Client
  participant W as Rail (pool asset)
  participant M as Any member (issuer)
  participant E as Exit
  C->>W: pay treasury, memo = entitlement pubkey + duration
  C->>M: request pass (payment ref)
  M->>M: verify on rail, run t-of-n FROST signing
  M-->>C: entitlement certificate + subset manifest
  C->>E: connect over the manifest's transport (A or B, §6.4), secure handshake
  C->>E: present certificate inside the channel
  E-->>C: session ticket (no response without a valid proof, O4)
  C->>E: streams and datagrams
```

1. **Bootstrap** from an invite (§5.2). Free pool: skip to step 5 with a self-generated key.
2. **Pay** on the rail in the pool asset; the transaction memo carries the client's fresh **entitlement public key** and the pass length (D15). Certificate claims derive from chain data, so members can verify issuance independently. Repeated signing may produce different signature encodings, but the certificates grant identical rights; no shared "already issued" set is needed.
3. **Issue.** The client asks any member. That member verifies the payment on the rail, then collects `t` FROST signatures. The result is a **pool-signed entitlement certificate** (`pool_id`, entitlement key, validity window, payment ref). It carries no payout-relevant attribute: it grants access only, and payouts never depend on which certificate a client holds (R6).
4. **Verify offline.** Exits and clients verify the cert against `pool_id` with no chain access at connect time.
5. **Connect, authenticate, use.** Transport selection from the manifest (§6.4), secure channel, certificate presented **inside** the channel, then session. Failures follow §6.4.4: they never fall open and never create a charge.
6. **Renew** by repeating steps 2–3 before expiry (`RENEW_ENTITLEMENT` delivers the new certificate). Renewal is always an explicit user action (R15).

Limits: certificates cannot be revoked within their window (L10); concurrent sessions per cert are limited only per exit (L14).

### 7.2 `PaymentRail` boundary

The rail is an abstract interface so the chain choice (O1) does not leak into protocol or accounting. Operations, not signatures:

| Operation | Purpose |
|---|---|
| `verify_payment(ref) → {asset, amount, memo, finality}` | Pass issuance |
| `clock() → (height, time)` | Epoch and slot anchoring |
| `randomness_seed(slot) → finalized_seed` | Observer assignment from a seed unavailable when the slot opens (A9) |
| `publish_payout_root(pool, epoch, root, member_sigs)` | Epoch result |
| `claim(pool, epoch, member, amount, proof)` | Pull-payment claim |
| `treasury_balance(pool)` | Sanity checks |

**Chain criteria** (O1): finality in minutes; claim fee ≪ typical payout; light-client verifiability; availability in target regions; a stable-value asset (A2); programmable treasury. Candidate families and chain-specific facts are **not verified** here.

**Treasury custody (O2):** on an EVM-class rail the simplest auditable option is a contract wallet holding the member set and verifying `t`-of-`n` ECDSA signatures from member settlement keys over the payout root. Alternatives: threshold ECDSA (`cggmp21`, young [U]) or FROST over secp256k1 with an on-chain verifier [U]. Entitlements (off-chain only) use FROST-Ed25519 (D3). The two mechanisms are intentionally separate.

### 7.3 Pricing and revenue recognition

- Pass price and length are pool parameters (D). No refunds (R7: best effort).
- Revenue for epoch `e`: `R_e = Σ_passes a_i · overlap(pass_i, e) / duration_i`, i.e. a pass's amount accrues **linearly over its validity** (members are paid for the period they actually stand by). Integer arithmetic in base units with a deterministic rounding rule (§7.4).

### 7.4 Same-asset uptime-only payout (R5, R6; D10, D13)

For epoch `e`, member `m` with verified up-slots `u_{m,e}` (0…288), pool total `P_e = Σ u_{m,e}`:

```
payout_{m,e} = floor( R_e × u_{m,e} / P_e )          (u128 integer math)
dust_e       = R_e − Σ_m payout_{m,e}                 (carried into R_{e+1})
if P_e = 0:  R_e rolls over in full
```

- The only per-member input is `u_{m,e}`, observer-verified up-slots after admission (§4.4). Traffic, client choice, node capacity, member age, bond size, probation or vesting status and any ramp or multiplier are **not inputs** (R6).
- A member's first paid epoch is the first epoch after activation. Slots before activation, including pre-admission observation, earn nothing because the node was not yet a member; after activation nothing is withheld or delayed.
- Penalties never alter this formula. A provable fault is handled only by bond slashing and removal (§4.4, O6).
- Payout is in the **treasury's own asset** (R5): no swap, no price oracle.
- Results are published as a **Merkle root** of `(member, epoch, amount)`; members **pull** their claim and pay the claim fee (D13). Pools may batch several epochs per claim.
- A **challenge window** lets any member refuse to co-sign (or object to) a root that does not match the recomputed verdicts. The window checks aggregation, **not truth**: the chain cannot verify "was up" (L8).

## 8. Observation: uptime evidence

### 8.1 Assumptions rather than self-report

Self-reported time (member says "I was up") and local clocks are **never** inputs to payout. Self-reports may be used only for scheduling hints. What replaces them:

| Assumption | Statement |
|---|---|
| A9 | A future finalized block hash is an adequate observer seed; the rail clock anchors slots |
| A4 | Colluding observer fraction `f ≲ 0.2` |
| A11 | Observer errors are independent |
| A12 | Observer paths approximate client paths |
| A13 | Probes are not trivially distinguishable from client traffic |

### 8.2 Probe, slot, verdict (D9)

- **Slot.** Index = `⌊(chain_time − genesis_time) / 300 s⌋`; a slot is anchored to the rail's clock, never to members' clocks.
- **Observer assignment.** For each `(slot, target)`, choose `k = 8` distinct observers, excluding the target, from a seed block finalized early in the slot. The delayed seed is not knowable when the slot begins; O16 must ensure enough of the slot remains for probing. Same-ASN observers are excluded where known.
- **Probe.** Up to `m = 3` attempts spread across the remaining slot. Success = (a) a handshake on the client-facing protocol (A or B per DR-1) that authenticates the node's member key, using a **probe entitlement** that grants no traffic and creates no charge (R15), and (b) a signed challenge response bound to a fresh chain value (proves freshness without trusting local clocks). The v1 definition of "up" is *reachable and serving the handshake*. A real **egress canary** (does the exit actually forward?) is O8.
- **Report.** Each observer signs its per-slot result.
- **Verdict.** A slot counts as **up** iff ≥ `θ = 5` of the `k = 8` assigned observers report success. Missing reports count as not-up (bias toward down).
- **Aggregation.** A rotating collector gathers reports over gossip, computes `u_{m,e}`, and proposes a payout root. Everyone with the reports can recompute it; members refuse to co-sign a mismatch.

### 8.3 Verdict model [V: computed this session; model only]

Binomial model with independent observer errors; `e` = an honest observer's false-down rate after retries; `f` = colluding fraction of assigned observers. "Forge" = colluders alone reach `θ` and mark a dead node up. "Deny" = colluders alone reach `k−θ+1` and mark a live node down.

| Scenario | `θ=5` | `θ=6` |
|---|---:|---:|
| Live node, `e = 5%`: P(verdict up) | 0.9996 | 0.9942 |
| Live node, `e = 15%`: P(verdict up) | 0.9786 | 0.8948 |
| `f = 0.10`: forge / deny | 0.0004 / 0.0050 | < 0.0001 / 0.0381 |
| `f = 0.20`: forge / deny | 0.0104 / 0.0563 | 0.0012 / 0.2031 |
| `f = 0.33`: forge / deny | 0.0846 / 0.2519 | 0.0187 / 0.5236 |

`θ=5` is proposed because it keeps honest false-down low while holding forgery at the percent level for `f ≤ 0.2`. Real error rates and correlation are unmeasured (O16, §11 Phase 3). Because the assigned observers are sampled from the *member set*, the model is only as good as the Sybil defences in §9.

### 8.4 Limits

- **L8:** observation proves reachability, not service quality. A node can be "up" and useless. This is a direct consequence of R6 (uptime-only, traffic-blind); clients can only react by leaving the pool.
- A node that knows member IPs can recognize probes (O9). Mitigations to study: randomized timing, relayed probe paths, pool-funded probe entitlements indistinguishable from client certificates [U].

## 9. Sybil and collusion

Linear uptime payout rewards creating identities (L6). **Identity cannot be bound to a person without a trusted registry**, so defence is economic and probabilistic.

| Attack | Mitigation (D11) | Residual |
|---|---|---|
| Many identities on one machine | 1 member per public IP; reflexive address visible to observers [U] | Many cheap VPS (cost of ≥ 1 host per identity, the intended economic floor) |
| Many identities across providers | ≤ 20% per ASN; admission cap per epoch; supermajority admission; bond | ASN data is spoofable by provider-hopping [K]. L6 stands |
| Hit-and-run (join, earn, leave) | Unpaid observation before admission; admission cap; bond (provable faults only, separate from payout math) | An admitted member earns by uptime from its first epoch and may leave at any time; the attacker's cost is the unpaid observation period plus the bond's opportunity cost. No payout-side penalty exists (R6). Residual: L6 |
| Forge uptime for dead/fake nodes | `θ`-of-`k` verdict with unpredictable observers | Needs ≥ `θ` colluders per slot (§8.3) |
| Deny live competitors | Same quorum | Needs ≥ `k−θ+1` colluders |
| Treasury theft | `t`-of-`n` custody | **≥ `t` colluders control the treasury (L7)** |
| Free-pool abuse | Per-key/IP caps; local limits | Cheap identities (L13) |
| Censor as client | Subsets, per-identity cost | L4, L13 |

**Collusion bound summary:** ≥ `θ`=5 of 8 observers per slot forge uptime; ≥ 4 of 8 deny it; ≥ `t` members seize the treasury. These are the explicit trust limits of the design.

## 10. Rust implementation boundaries (R9)

These are candidates, not locked dependencies. Recheck API fitness, maintenance, licensing and security before implementation (Phase 0).

| Area | Candidate direction | Unresolved concern |
|---|---|---|
| Member connectivity and discovery | `iroh` for node identity, NAT traversal, relay and member gossip (D2); `pkarr`/Mainline for address lookup | Censored-network reachability, relay behavior and whether B can reuse the same connectivity |
| OSP core | Existing `osp-core` crate for transport-independent frames and session lifecycle | Adapters must provide authentication, transcript binding, wire encoding and recovery; the crate does not implement these |
| Transport A | `iroh`/QUIC and, if needed, TLS 1.3 over TCP with a multiplexer | Fingerprinting, customization and probe behavior |
| Transport B | Established handshake/AEAD such as Noise (`snow`) or TLS key material; Overnet owns packet handling | Nonce/replay discipline, loss recovery, congestion control and NAT traversal need design and review |
| Pool signing | FROST-Ed25519 for pool manifests and entitlement certificates | Resharing when membership changes (O7); treasury custody is separate (O2) |
| Payment rail | A Rust EVM client such as `alloy`, if O1 confirms an EVM-class rail | Chain, light-client verification and custody are undecided |
| Encoding and storage | Deterministic CBOR or another canonical format; embedded KV or SQLite | Signed data requires canonical encoding (O15); persistence model is unspecified |
| Client networking | Local proxy first; TUN device and userspace stack only if TUN is selected (O18) | Platform leak behavior and implementation complexity |
| Runtime and operations | Tokio, structured logging, configuration and rate-limit libraries | Privacy-preserving logs and dependency review |

## 11. Phased validation plan

Each phase has exit criteria. A failed criterion changes the design (O#) rather than being waived.

| Phase | Goal | Work | Exit criteria |
|---|---|---|---|
| **0. Spec lock** | Settle decisions | Review of this RFC; resolve O1, O2, O6, D9; **O22 (budgets, panel, corpus, tie-break) before Phase 2**; dependency licence/audit review; choose spike order | Reviewers sign off; open list triaged |
| **1. NAT & reachability lab** | Replace [U] with data | Linux network-namespace lab emulating easy, hard (symmetric) and CGNAT with UDP-blocked cases; iroh direct/relayed success matrix; small volunteer sample on real ISPs | Measured direct-vs-relayed rates per NAT pair; required reachable-member ratio (D5) set from data |
| **2. OSP semantics + A/B alternatives** | Produce the evidence for DR-1 and prove semantics are transport-independent | Compare A/C1, A/C2, B-1 and B-2 under the predeclared lab method in §6.9; test transport customization, B feasibility, fault recovery, leaks and kill switches | DR-1 resolved by the §6.9 rule (A, B, or neither); no fail-open, no downgrade or new charge in fault-injection tests; probe behavior matches claims. **Does not claim anything about real national firewalls** |
| **3. Pool state & observation** | Validate §8 | Deterministic simulation of verdicts (k, θ) with churn, correlated outage and collusion; multi-node testbed; compare observed vs ground-truth uptime; define "up" incl. egress canary (O8) | Honest false-down < 1% under measured churn; forge/deny within the §8.3 model; probe-indistinguishability study (O9) |
| **4. Payment rail on a testnet** | Validate §7 | `PaymentRail` against a **testnet only**; pass → FROST entitlement → epoch root → claim; accounting property tests (sum ≤ R, determinism, dust carry) | Deterministic accounting; no real funds involved |
| **5. Adversarial review** | Security | External review of OSP/crypto composition and treasury contract; Sybil/collusion simulations; red-team of probing and enumeration | No unresolved high findings; funding limits for any later pilot defined separately |
| **6. NixOS module (future)** | R10 | §12 | Out of scope here |

## 12. Future NixOS module boundary (R10)

Specified only so the daemon is designed to be packageable; nothing is built now.

| Aspect | Boundary |
|---|---|
| What the module wraps | **One thing:** the `overnetd` node daemon as a hardened systemd service (state directory, unprivileged user, restricted capabilities) |
| Options (illustrative) | `enable`, `package`, `pool` (invite/pool id), `identityKeyFile` (path), `transports` (UDP/TCP ports, `openFirewall`), `exitPolicy`, resource limits, freeform `settings` rendered to the daemon's config file |
| Secrets | **Paths, never store contents** (credentials via `LoadCredential` or a secrets manager). Identity key and settlement key never enter the Nix store |
| Out of scope for the module | Wallet/treasury operations, pool governance (votes, admissions), client app, chain node |
| Daemon requirements this imposes now | Fully configurable by file + environment + credential paths; no interactive setup; graceful reload; no network access at build time; deterministic config schema |
| Testing | `nixosTest` VM scenarios reusing the Phase 1 NAT lab |

## 13. Open questions, risks and limits

### 13.1 Open decisions

| ID | Question | Needed by |
|---|---|---|
| O1 | Which chain/asset for the first pool (A3) | Phase 0 |
| O2 | Treasury custody: contract multisig vs threshold ECDSA vs on-chain FROST verifier | Phase 0 |
| O3 | Secure-channel binding per transport: QUIC-TLS exporter vs Noise inside stream; TLS raw public keys vs certificates; for B, how the handshake transcript binds the OSP hello | Phase 2 |
| O4 | Active-probe resistance mechanism (silent drop, decoy, pre-shared knock) without novel crypto; applies to A and B | Phase 2 |
| O5 | TLS fingerprint strategy for A over C2; real web server in front for public members | Phase 2 |
| O6 | Bond size and slashing conditions (provable faults only). Vesting, probation weights, ramps and any other payout modifier are **rejected**: payout is strictly uptime-only after admission (R6) | Phase 0 |
| O7 | FROST resharing when the member set changes; stable `pool_id` | Phase 4 |
| O8 | "Up" definition: add an egress canary | Phase 3 |
| O9 | Probe indistinguishability from client traffic | Phase 3 |
| O10 | Who pays for relay bandwidth under uptime-only payouts | Phase 1 |
| O11 | Pool directory and stale-hint recovery without a coordinator | Phase 2 |
| O12 | Paying from inside a censored network | Phase 5 |
| O13 | Exit operator liability, minimum exit policy, abuse handling | Phase 0 |
| O14 | Multi-hop option | Later |
| O15 | Deterministic encoding for signed structures | Phase 2 |
| O16 | Validate `n_min` and tune `t`, `k`, `θ`, `m`, seed timing, slot/epoch length and keepalive timers | Phase 3 |
| O17 | Unlinkable payment→entitlement credentials | Later |
| O18 | TUN mode in v1 or after proxy mode | Phase 2 |
| O19 | **DR-1: A or B** (§6.10). Undecided; decided by the matched evaluation and rule of §6.9, after Phase 2 | Phase 2 results |
| O20 | Stream recovery: RM0 (session resume, streams reset) or RM1 (explicit stream state, `T_hold`) for v1 (§6.8) | Phase 2 |
| O21 | For B: wire-profile distribution through the manifest, the cost of trial-processing up to two active profiles before authentication, and, for B-2, which protocol is imitated and who maintains it | Phase 2 |
| O22 | Reviewer sign-off on budgets E1–E3, the panel, the held-out corpus and the tie-break, before Phase 2 starts (§6.9) | Phase 0 |

### 13.2 Limits (stated, not solved)

| ID | Limit |
|---|---|
| L1 | Hard NAT on both ends without a relay: no connection |
| L2 | A pool with no reachable peer and no volunteer relay: no connection |
| L3 | Allow-list-only networks and total shutdowns: no tunnel can exist |
| L4 | Exit-node-only networks are IP-enumerable by a censor acting as a client |
| L5 | Chain RPC, DHT and relays can themselves be blocked |
| L6 | Uptime-only payout is Sybil-linear; defences are economic and probabilistic |
| L7 | ≥ `t` colluding members control the treasury |
| L8 | Observation proves reachability, not service quality |
| L9 | Exit failover resets in-flight TCP connections to destinations |
| L10 | Entitlements cannot be revoked within their window |
| L11 | Single-hop exit sees client IP and destination; no-logging is unenforceable |
| L12 | No traffic-analysis or timing-correlation protection |
| L13 | Free pools are cheap to enumerate and abuse |
| L14 | Concurrent-use limits per entitlement are enforced only per exit |
| L15 | UDP over a TCP-based transport suffers head-of-line blocking |
| L16 | Stream survival across a transport change needs explicit stream state (RM1); without it streams reset. Across an exit change flows are always lost (L9) |
| L17 | Lab-matched classification tests do not predict real national censors; passing them is necessary evidence, not proof (L3) |

### 13.3 Risk register (top items)

| Risk | Likelihood | Impact | Response |
|---|---|---|---|
| Transport blocked or classified faster than shipped | High | High | Keep transport and wire-profile replacement independent of pools and payments; A vs B decided by §6.9 evidence; plug-in slot (C3) under A |
| B's new packet protocol has a flaw (nonce reuse, replay, loss-recovery bug) | Medium | High | Under B only: external review (Phase 5); established primitives only (D8); E4 counted in the decision |
| Observation gamed by probe-aware members | Medium | High | O8, O9; Phase 3 study |
| Operator legal exposure deters members (A10) | High | High | O13 |
| Sybil flood dilutes honest members | Medium | High | §9; admission and economics |
| Treasury custody bug | Low–Medium | Critical | O2; external review; testnet-only until Phase 5 |
| Reachable-member shortage | Medium | Medium | D5; Phase 1 data |
| Dependency immaturity (young TUN/stack crates, unstable iroh features) | Medium | Medium | Spikes; pin versions |

### 13.4 Evidence limits

The cited studies and library documentation do not establish that either transport works against real censorship or that the proposed Rust integrations are suitable. No A/B prototype, NAT success measurement, failover measurement or external security review exists. Budgets and observer parameters are proposals, not measured results; chain-specific claims remain open under O1.

## 14. References

- Wu et al., *How the Great Firewall of China Detects and Blocks Fully Encrypted Traffic*, USENIX Security 2023 — https://www.usenix.org/conference/usenixsecurity23/presentation/wu-mingshi
- Alice et al., *How China Detects and Blocks Shadowsocks*, IMC 2020 — https://gfw.report/publications/imc20/en/
- Frolov & Wustrow, *The use of TLS in Censorship Circumvention*, NDSS 2019 — https://www.ndss-symposium.org/ndss-paper/the-use-of-tls-in-censorship-circumvention/
- OONI et al., *Iran technical multistakeholder report* (Sep–Oct 2022) — https://ooni.org/post/2022-iran-technical-multistakeholder-report/
- OONI, *Russia blocks amid the Russia-Ukraine conflict* (Mar 2022) — https://ooni.org/post/2022-russia-blocks-amid-ru-ua-conflict/
- Xue et al., *Bypassing Tunnels: Leaking VPN Client Traffic by Abusing Routing Tables*, USENIX Security 2023
- Tailscale, *How NAT traversal works*
- iroh and iroh-relay documentation and READMEs; pkarr README; ZF FROST README; gotatun README
- Rust crate and protocol documentation referenced in §10; verify specific versions and APIs when dependencies are selected
- RFC 9591 (FROST), RFC 8949 §4.2 (deterministic CBOR) [K]
