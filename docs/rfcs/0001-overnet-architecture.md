# RFC 0001: Overnet — decentralized, crypto-only, exit-node VPN

| | |
|---|---|
| Status | Draft for review (architecture, specs and plan only) |
| Scope | Architecture and specification. This document does not authorize deployment or use of funds. |
| Related | [RFC 0002](0002-osp-transport-selection.md): OSP transport selection (DR-1); [RFC 0003](0003-cover-protocols.md): cover protocols; [glossary](glossary.md); [implementation tasks](../tasks.md) |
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

The main unresolved decisions are the cover-profile choice (DR-1, [RFC 0002](0002-osp-transport-selection.md), [RFC 0003](0003-cover-protocols.md)), remaining transport details (O3–O5, O23–O27), and pool/observer validation (O7–O12, O16–O18, O20), plus evaluation results (O22).

## 1. Summary and non-goals

Overnet is a network of **exit nodes only**. A client joins a **pool** (a cluster of nodes), and the pool sells access for crypto. Clients pay the pool, never a node. The pool's revenue is split among members **in the same asset, by verified uptime only**. Nodes may sit behind NAT. This RFC proposes client↔exit session semantics (**OSP**) for hostile networks. OSP has no wire image of its own: it runs encrypted inside widely used **cover protocols** such as WebRTC video calls or browser-like HTTPS (§6.4, RFC 0003), and the choice of cover profiles is **not yet made**.

```mermaid
flowchart LR
  subgraph CD["Client device"]
    APP[Apps] --> CL["Overnet client<br/>proxy or TUN"]
  end
  WAL[Client wallet] -- "pay pool asset, memo = entitlement key" --> CHAIN[(Payment rail)]
  CL -- "OSP inside a cover protocol (§6.4)" --> EX1[Exit A]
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
| R11 | A client↔exit communication protocol, "future proof" against national blocking (e.g. Iran, Russia, China). Client-to-exit portion only; design only; transport-independent session semantics (OSP) kept separate from the underlying transports; **no guaranteed connectivity**; **no custom cryptography**. **Overnet owns no wire image:** on the wire OSP is carried only inside widely used cover protocols produced by real or faithful stacks, because unknown protocols are blocked (maintainer direction, RFC 0003; §6.4). |
| R12 | This phase delivers architecture, specs and a plan only. |
| R13 | **No fail-open.** No failure of transport, handshake, version, authentication or manifest verification may lead to unencrypted, unauthenticated or direct (non-tunnelled) traffic (review direction; §6.5). |
| R14 | **No downgrade.** A peer or on-path party cannot cause a weaker cover profile, channel version, OSP version or security level than the client's declared minimum (review direction; §6.5). |
| R15 | **No new charge.** Failed handshakes, retries, transport switches, resumption and exit failover never create a payment or consume entitlement; payment happens only on an explicit user action (review direction; §6.5, §7.1). |
| R16 | **Explicit failure semantics.** Invalid-version and authentication failures have specified, distinct, observable outcomes on both sides (review direction; §6.5). |

| ID | Assumption |
|---|---|
| A1 | No dedicated coordinator is required; members may perform coordination functions. |
| A2 | One asset per pool. Stable value is generally preferred, but the first pool uses native Toncoin on TON; the maintainer accepts its price volatility (O1). A different asset means a different pool. |
| A3 | The first pool uses TON, a non-EVM chain, for treasury, pass purchases and payouts. TON-specific time, finality and message semantics sit behind the `PaymentRail` boundary (§7.2) and must be validated on testnet before real funds. |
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
| `osp-core` | OSP session and frame semantics (§6.2, §6.3), identical under every cover profile | No |
| `overnet-cover-*` | Cover profiles: carriage, shaper and cover stack per profile (WebRTC, HTTPS, HTTP/3) plus a plug-in slot. Which exist depends on DR-1 (RFC 0002 §6, RFC 0003) | Yes |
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
| Bond `B` | `2 × C_root` TON | Same fixed amount for every member in a pool; `C_root` is its configured maximum per-root funding amount (O2, O6) |
| Maximum payout-root funding `C_root` | Pool parameter, fixed at genesis | Claim contract will reject funding or claims above this per-root cap (O2) |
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
4. **Exit/removal.** Voluntary exit after notice; a member with zero verified slots for 30 consecutive epochs is auto-pruned, with the bond returned after their outstanding root-challenge windows close (D11).

**Key separation (D1, D3):** node identity Ed25519 (iroh EndpointId [V]); per-member settlement key for the rail; pool group key (FROST-Ed25519) for entitlements and manifests. Settlement keys are never shared with the node's network identity.

**FROST coordinator caveat:** a FROST signing session has a coordinator that relays rounds. Here it is *any member for that one request* and can only cause denial of service, not forge signatures. It is a function, not a role (R1) [K].

### 4.4 Admission

| Step | Rule |
|---|---|
| 1. Join request | Node ID, settlement address, bond transaction reference |
| 2. Observation first | The candidate is probed like a member for ≥ 3 epochs **before** any vote. These epochs are **unpaid**: a candidate is not a member and holds no share |
| 3. Vote | `t`-of-`n` signatures; caps and diversity rules (§4.1) checked by every voter |
| 4. Activation | Membership takes effect at the next epoch boundary after ratification. **From that epoch on, payout is strictly by observed uptime (§7.4).** There is no probation weight, ramp, multiplier, escrow or delayed share. Admission is the only gate; it is applied *before* membership, never as a modifier of a member's share |
| Bond | Each member locks the pool's fixed `B` at join. It is returned on exit after any root-challenge windows they participated in close. Slash only for provable equivocation; slashing never changes payout calculations. See O6. |

## 5. Discovery, bootstrap and NAT reachability

### 5.1 Reachable peer vs required dedicated coordinator

| Term | Definition | Allowed under R1? |
|---|---|---|
| **Reachable peer** | An ordinary member that happens to accept inbound connections (public IPv4/IPv6, router-mapped port via UPnP/NAT-PMP/PCP, or easy NAT). It may *volunteer* relay and rendezvous service. It earns by uptime like anyone else. | Yes |
| **Relay (volunteer)** | A reachable peer (or any third party) forwarding encrypted bytes when hole punching fails. Replaceable; not named in the protocol. | Yes (optional infrastructure) |
| **Required dedicated coordinator** | A fixed always-on service without which the network cannot function (central tracker, signalling server, account database, mandatory relay). | **No** |

The protocol must never name or hard-code such a service (R1). The v1 software MAY ship **editable default relay and bootstrap hints** (public DHT bootstrap nodes, community relays) for convenience; they are configuration, not protocol dependencies (D4). Whether shipped defaults erode R1 in practice is O11.

### 5.2 Discovery and bootstrap (D4)

1. **Invite blob** (out of band): `pool_id`, a manifest hash, a few member node IDs with optional address/relay hints, cover-profile hints (§6.4, §6.5), and a version.
2. **Resolve members** by node ID using iroh address lookup (pkarr signed records over the Mainline DHT [V: iroh docs, pkarr README]), or use the hints. Lookup is pluggable [V].
3. **First contact** returns a **subset manifest** (D12): ~8 members chosen per client, with Merkle inclusion proofs to the signed manifest root. The client verifies against `pool_id` without chain access.
4. **Refresh**: any member can supply a newer subset manifest in-band. A client whose hints are all stale and whose DHT is blocked is stranded (O11).

### 5.3 NAT reachability with exit-node-only software (R2, A6)

[V] Tailscale's NAT-traversal write-up distinguishes easy vs hard (endpoint-dependent) NAT, notes that hard+hard is unreliable without a relay, and covers CGNAT. [U] Success rates were **not measured** here; Phase 1 measures them (§11).

| Exit side | Client side | Expected path | Needs a reachable peer? |
|---|---|---|---|
| Public IP / IPv6 / UPnP-mapped | any | Direct | No |
| Easy NAT | Easy NAT | Hole punch (ICE for WebRTC covers); signalling via any already-connected peer or relay | Yes, for signalling |
| Easy NAT | Hard NAT | Hole punch often possible with port-spraying tricks [V: Tailscale] | Yes, signalling |
| Hard NAT | Hard NAT | Usually **relayed** [V] | Yes, a relay |
| CGNAT, no mapping | any | Behaves as NAT type of the carrier-grade device; often hard | Yes |
| UDP blocked (either side) | any | TCP-based cover (TURN over TLS 443, or HTTPS profiles; RFC 0003 §3); TCP simultaneous open is unreliable [K] | Yes, a TCP-reachable relay |
| **No reachable peer in the pool and no volunteer relay** | any | **Impossible** | — (L1, L2) |

- **L1 (impossible):** hard NAT on both ends with no relay.
- **L2 (impossible):** a pool whose members are all outbound-only, with no reachable bootstrap peer and no volunteer relay. Someone must be dialable.
- **L3 (impossible):** networks that allow only an allow-list of destinations, or total shutdown (mobile-network outages were reported in Iran in 2022 [V: OONI et al.]; Russian SNI and CIDR allow-lists were reported in 2025 [V: net4people#490]; their extent is not characterized here). OSP cannot create connectivity that does not exist.

**D5 reachability policy:** a pool should maintain ≥ 3 publicly reachable members (public IP, IPv6, or mapped port) as built-in rendezvous/relay capacity, and members should enable port mapping (iroh has a `portmapper` feature [V]). Relay bandwidth is **not paid** by the uptime-only rule (R6); O10 asks whether this is sustainable.

## 6. Client↔exit protocol (OSP)

### 6.1 Scope and stance

R11 asks for a client↔exit protocol that holds up under national blocking. This RFC fixes what is common to every cover: the session semantics (§6.3), the rules R13–R16 (§6.5), the crypto policy (D8, §6.7) and recovery (§6.9). OSP never appears on the wire; which cover protocols carry it is covered in [RFC 0003](0003-cover-protocols.md) and decided by DR-1 ([RFC 0002](0002-osp-transport-selection.md)).

"Future-proof" means *agility and measured evidence*, not invisibility or guaranteed connectivity (L3). Published studies show that both standard-protocol fingerprints and custom encrypted traffic can be classified or blocked (§14); none measured Overnet.

### 6.2 Layers

| Layer | Responsibility | Depends on the transport choice? |
|---|---|---|
| **Session & frame semantics (OSP core)** | Session identity, streams, datagrams, flow control, keepalive, padding frames, rekey, resumption, graceful drain, anti-replay, capability negotiation. A *frame* is a logical packet, independent of how a transport packetizes it | **No** |
| **Secure channel** | Confidentiality, integrity, forward secrecy, exit authentication by member key, client authentication by entitlement, channel binding, replay protection | Always an *established* construction (D8); packing and binding differ (O3) |
| **Cover (carriage, shaper, cover stack)** | Reliability, ordering, loss recovery, congestion control, multiplexing, path and NAT handling, traffic shape and the outer wire image, which always belongs to a widely used protocol | **Yes:** the DR-1 variable ([RFC 0003](0003-cover-protocols.md)) |

### 6.3 Session and packet semantics (R, transport-independent)

| Element | Specification |
|---|---|
| Session | `SessionID` (128-bit random, created inside the secure channel). Bound to the exit key and the client's entitlement key. The *session and entitlement* survive a transport change to the same exit via a resumption ticket issued inside the channel. **Streams do not survive unless stream recovery (RM1, §6.9) is in force** |
| Streams | Reliable ordered bidirectional; one per proxied TCP connection. `OPEN(target)` where target is a hostname:port or IP:port. **Name resolution happens on the exit** (no client DNS leak). Under RM1 each stream also has byte offsets and acks (§6.9) |
| Datagrams | Unreliable, for UDP flows; `flow_id` per UDP association; max size negotiated per path (PMTU is O-level: [U]). Never recovered across a transport change |
| Control | `PING/KEEPALIVE`, `PADDING`, `PATH_PROBE`, `DRAIN/GOAWAY`, `REKEY`, `RENEW_ENTITLEMENT` (delivers a certificate for a payment the user already made; it never triggers a payment, R15), `MANIFEST_DELTA`, `TRANSPORT_HINT`, `VERSION_UNSUPPORTED`, `AUTH_FAILED` (§6.5) |
| Flow control | Per-stream and per-session credit, so one stream cannot starve others |
| Negotiation | Three separate version domains (§6.5): the wire/transport profile is fixed **before** connecting from the signed manifest; the secure-channel version is fixed by that profile; OSP version and capabilities are exchanged **inside** the secure channel, bound to the handshake transcript. No fixed magic bytes, ports or plaintext version fields at the OSP layer; unknown extensions are ignored (GREASE-style) [K] |
| Padding | `PADDING` frames feed the per-profile shaper, which fits traffic to the cover's model (RFC 0003 §4–§5). Shape matching against a cover is evaluated (RFC 0002 §5); general traffic-analysis and timing-correlation resistance is **not** claimed (L12) |
| Anti-replay | Entitlement validity window plus handshake freshness and per-session packet numbers; replayed handshakes are rejected |
| Mode | `MASQUE`-like proxy semantics (TCP connect and UDP associate) at the application layer; no raw IP packets in v1 |

### 6.4 Cover profiles (DR-1, undecided)

OSP is carried only inside **cover profiles** ([RFC 0003](0003-cover-protocols.md)). Each profile names a widely used protocol and a concrete **cover model**, which is a real browser or app whose fingerprint and traffic shape are matched. The candidates are:

- **V-M:** WebRTC video call, with OSP in the RTP media. This is the lead candidate because it is P2P and traverses NAT natively.
- **V-D:** WebRTC data channel.
- **V-T:** a WebRTC cover relayed over TURN/TLS 443.
- **H-R / H-D:** browser-like TLS 1.3 HTTPS, either with a borrowed identity (H-R) or with the member's own domain (H-D).
- **Q:** HTTP/3.
- **C3:** a plug-in slot.

Overnet's own protocol elements stay inside the encryption. The only things it adds to the wire are timing, sizes and rate, set by the shaper. The former Alternative B, an Overnet-owned wire image, is withdrawn (RFC 0002 §1).

[RFC 0002](0002-osp-transport-selection.md) holds the evaluation budgets and the decision rule. Pools, payments and observation (§4, §7, §8) do not depend on the outcome. The manifest lists cover profiles and models.

### 6.5 Rules common to all transports (R13–R16)

**Three separate version domains**

| Domain | Where it is decided | Mechanism | Downgrade control |
|---|---|---|---|
| 1. Cover profile and model (and the cover's own DTLS/TLS/QUIC version) | **Before connecting**, from the pool-signed manifest | Not negotiable on the wire; the cover's own version negotiation follows the model | The manifest is signed; the client enforces `min_cover_profile`; transport-level version negotiation is accepted only at or above the minimum and is authenticated by the channel transcript [K] |
| 2. Secure-channel version and suite | Fixed by the cover profile | One suite per profile in v1; no negotiation outside the handshake transcript | Nothing to negotiate means nothing to downgrade |
| 3. OSP version and capabilities | **Inside** the channel | OSP hello and reply bound to the transcript | `min_osp_version` from the manifest; an unauthenticated party cannot alter it |

**Explicit failure semantics (R16)**

| Condition | Exit does | Client does | Charge (R15) |
|---|---|---|---|
| Unknown cover parameters, malformed or replayed first flight (before authentication) | No OSP reply; the cover model's own behavior toward an unknown peer (e.g. ignoring STUN without valid ICE credentials) | Timeout, then the next manifest entry. Not reported to the user as a version error | None |
| Secure-channel handshake fails (bad signature, wrong exit key) | Closes | Abandons that exit. **Never** accepts an unauthenticated exit | None |
| Authenticated, OSP version unsupported | `VERSION_UNSUPPORTED{supported[]}` inside the channel, then close | Picks the highest mutual version at or above `min_osp_version` and reconnects once. If none exists: stops and shows "update required" | None |
| Entitlement invalid, expired, wrong pool or replayed | `AUTH_FAILED{coarse_code}` inside the channel, then close; no stream is processed | Hard failure for that exit and certificate: no retry with the same certificate. Surfaces "renew or wrong pool" and **never auto-pays** | None |
| Every manifest entry has failed | n/a | Closed state | None |

Failure codes stay coarse so they do not serve as a probing oracle (O4).

**Rules**

- **R13, no fail-open.** Every failure ends in either a different *authenticated* session or a closed state. In TUN mode the kill switch stays engaged; in proxy mode the local connection is refused. Never direct egress, never an unauthenticated exit, never cleartext.
- **R14, no downgrade.** The client holds `min_cover_profile`, `min_osp_version` and `min_channel_suite` from the signed manifest. Fallback is only among manifest-listed cover profiles that meet those minimums, and the user can see which one is active. An exit, relay or on-path party can cause a *failure* but not a weaker session. A timeout never selects a weaker option.
- **R15, no new charge.** Payment happens only on an explicit user action in the wallet flow (§7.1). The entitlement certificate is issued from the on-chain payment and is *presented*, not *spent* (D15). Handshake failures, retries, transport switches, resumption and failover re-present the same certificate at no cost. `RENEW_ENTITLEMENT` only delivers a certificate for a payment already made. Nothing an exit sends can trigger a payment.
- **R16, explicit failure.** The frames and client behaviors in the table above are normative for every cover profile.

### 6.6 Censorship threat model

| Threat | What the design does | Limit |
|---|---|---|
| IP/port blocking | Many exits; per-client **subsets** (D12); relays as a second address surface | A censor posing as a paying client can enumerate its subset over time; **exit-node-only networks are IP-enumerable** (L4) |
| DPI / entropy / fingerprint / unknown-protocol blocking | No Overnet wire image. Every profile is a widely used cover produced by a stack matching a named model; **agility** is replacing the profile or model, never the semantics (RFC 0003 §5) | Implementation fingerprints get blocked: Pion DTLS quirks blocked Snowflake in Russia [V: Bocovich et al. 2024]; rustls ClientHello differs from browsers [K] (O5, O27). Multimedia tunnels can be ML-detected [V: Barradas et al. 2018]. Decided by measurement, not argument (RFC 0002 §5) |
| Active probing | An exit must behave like the cover model toward unauthenticated peers and never reveal OSP (design goal derived from R11; mechanism O4) [V: Alice et al. 2020 show the GFW probes servers] | WebRTC: ICE credentials gate the responder; browser behavior is [U]. TLS/QUIC responders reveal themselves unless handled specially [U] |
| Blocking dependencies (DHT, chain RPC, relays, app stores) | Invite-embedded hints; plural relays; offline entitlement | Payment from inside a censored network (O12); L5 |
| Throttling / shutdown / whitelist networks | Multiple profiles; residential in-country members avoid rules aimed at foreign datacenters [V: net4people#490]; bounded interference response (RFC 0003 §5) | SNI/CIDR allow-lists: **L3, nothing to be done**; cover throughput ceiling (L18) |
| Traffic analysis / timing | Per-profile shaper matches the cover model's envelope | Shape matching is evaluated, not guaranteed; timing correlation is **L12** |
| Client leaks | **Fail-closed** by default in TUN mode (kill switch); IPv6 and DNS handled; routing-table attacks considered [V: Xue et al. 2023 found most tested VPN clients leaked in some attack] | Needs platform-specific testing (Phase 2) |

### 6.7 Crypto policy (D8)

No new primitives, no novel handshakes, under any cover profile. The secure channel is the cover's own standardized construction: DTLS-SRTP (and DTLS for data channels) for WebRTC covers, TLS 1.3 for HTTPS covers, QUIC-TLS 1.3 for HTTP/3. Overnet's carriage and shaper are new protocol elements inside the encryption (RFC 0003 §2) and are in scope for maintainer-led security review. The exact construction and its channel binding to the entitlement are O3. Any change goes through maintainer-led security review (Phase 5).

### 6.8 Privacy (what each party sees)

| Party | Sees |
|---|---|
| Exit | Client IP (or relay IP), destination, and unencrypted payload |
| Relay | Both endpoints' IPs, volume and timing, encrypted payload [V] |
| On-path observer | Endpoint IPs, volume, timing, and the cover's wire image: STUN/DTLS hellos and RTP headers for WebRTC; ClientHello/Initial fields for HTTPS and HTTP/3 (RFC 0003 §3) |
| Observer/other members | The probed node's reachable address; probes show them nothing about clients |
| Chain | The payer address, the entitlement public key (memo), amounts |
| Exit **and chain together** | Can link a session to a payer address through the entitlement key. **Accepted in v1 and disclosed** (D15). Unlinkable credentials are O17 (`blind-rsa-signatures` exists [V], but threshold-blind issuance is not designed) |

v1 is **single hop**: the exit sees both who you are and where you go (L11). Multi-hop is O14. Software defaults should not log per-flow data; this cannot be enforced on a member's machine (L11).

### 6.9 Failure, recovery and failover

Two recovery modes exist. Which one v1 offers is O20; **no stream-survival claim is made for either until it is chosen and tested (RFC 0002 §5, E2)**.

| Mode | What survives a transport change to the same exit | Cost |
|---|---|---|
| **RM0: session resume only** | The session and the entitlement. **Every open stream and UDP flow is reset.** Applications reconnect | Simplest; nothing extra to hold |
| **RM1: stream recovery** | Streams too, **only if** every stream has explicit byte offsets and cumulative acks, both ends keep bounded retransmit buffers, and the exit keeps the session and its destination connections for a hold time `T_hold` (proposed 30 s; O20). Unacked data is resent after resume | Memory per session; limited to the exit process and its destination sockets surviving; more state to specify and test |

Without RM1's explicit state, nothing in OSP may promise that a stream survives a transport change (L16). Datagram (UDP) flows are never recovered in either mode.

| Event | Same exit or different exit | Outcome |
|---|---|---|
| Cover connection fails, exit alive (e.g. V-M to V-T, or to an HTTPS profile) | **Same exit** | Reconnect with the resumption ticket. RM0: streams reset. RM1: streams resume if within `T_hold` and buffers did not overflow, otherwise reset |
| Path change within one cover connection (Wi-Fi to LTE) | **Same exit** | WebRTC: ICE restart, as a real call does [K]. HTTP/3: QUIC migration [K]. TCP-based covers: the connection ends, so see the row above. Verify in RFC 0002 §5 |
| Exit process, host or path down | **Different exit** | New session on the next subset member using the same entitlement certificate, at no charge (R15). **All in-flight TCP connections and UDP flows are lost** because the new exit has a different source IP and no destination state (L9). No survival promise in RM0 or RM1 |
| Entitlement expires mid-session | Either | Session ends at expiry or its next rekey with `AUTH_FAILED(expired)`; the client asks the user to renew and **never auto-pays** (R15) |
| Detection | n/a | Missed keepalives (default about 15 s, tunable, O16) |
| All exits unreachable | n/a | Closed state (R13); refresh the subset via hints |

**Interruption is measured, not assumed.** Failover interruption is the time from the last application byte received before the fault to the first byte received after it on a resumed or new stream. RFC 0002 §5 also reports the fraction of streams preserved and the fraction reset.

## 7. Payments

### 7.1 Session flow (R8)

```mermaid
sequenceDiagram
  participant C as Client
  participant W as Rail (pool asset)
  participant M as Any member (issuer)
  participant E as Exit
  C->>W: transfer Toncoin to pool treasury; retain the TON transaction reference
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
5. **Connect, authenticate, use.** Transport selection from the manifest (§6.4), secure channel, certificate presented **inside** the channel, then session. Failures follow §6.5: they never fall open and never create a charge.
6. **Renew** by repeating steps 2–3 before expiry (`RENEW_ENTITLEMENT` delivers the new certificate). Renewal is always an explicit user action (R15).

Limits: certificates cannot be revoked within their window (L10); concurrent sessions per cert are limited only per exit (L14).

### 7.2 `PaymentRail` boundary

The rail is an abstract interface so the chain choice (O1) does not leak into protocol or accounting. Operations, not signatures:

| Operation | Purpose |
|---|---|
| `verify_payment(ref) → {asset, amount, memo, finality}` | Pass issuance |
| `clock() → (height, time)` | Epoch and slot anchoring |
| `randomness_seed(slot) → finalized_seed` | Observer assignment from a seed unavailable when the slot opens (A9) |
| `publish_payout_root(pool, epoch, nonce, root, total, approvals)` | Multisig-authorized epoch result; the contract fixes one nonce and accepts at most one root per pool and epoch |
| `claim(pool, epoch, member, amount, proof)` | One-time pull claim from the funded claims contract; no expiry |
| `treasury_balance(pool)` | Sanity checks |

**O1 decision:** TON and its native asset, Toncoin, are selected for the first pool; the primary client market is Russia, and the maintainer accepts Toncoin's volatility. TON's official site describes sub-second finality and Telegram integration, but this is not independent evidence of availability to the target clients. Test wallet/RPC reachability, chain-clock and finality semantics, observer-seed suitability, claim fees and payout behavior on TON testnet. No real funds are in scope before the payment path is reviewed.

**Treasury custody (O2):** use TON Core's Multisig V2 as the treasury, pinning the upstream revision without modifications. It uses order-based `t`-of-`n` approvals, and its orders can contain arbitrary actions, so signers must inspect each complete order. A dedicated Overnet claims contract receives epoch funding and accepts root-publication calls authorized by the configured Multisig V2 wallet. The contract fixes one nonce per `(pool_id, epoch)`, accepts exactly one root for that context, enforces the per-root cap `C_root`, verifies Merkle claims, and prevents duplicate claims. Leaves commit to `(pool_id, epoch, member, amount)`; the sum of claimable leaves cannot exceed the funded root total. Claims do not expire, and unclaimed balances remain in the contract. The contract also escrows member bonds and routes proven slashes to the pool treasury. Root approvals must include domain-separated, individually verifiable signatures by `t` current member keys over `(pool_id, epoch, nonce, root, total)`; the contract records them for equivocation proofs. A threshold aggregate signature alone cannot prove which member equivocated. Do not expose arbitrary withdrawal actions from the claims contract. The newer Tolk/Acton reference port is not used on TON mainnet. Entitlements (off-chain only) continue to use FROST-Ed25519 (D3).

### 7.3 Pricing and revenue recognition

- Pass price and length are pool parameters (D). No refunds (R7: best effort).
- Gross revenue for epoch `e`: `G_e = Σ_passes a_i · overlap(pass_i, e) / duration_i`, i.e. a pass's amount accrues **linearly over its validity** (members are paid for the period they actually stand by). Integer arithmetic in base units with a deterministic rounding rule (§7.4).
- The pool fixes the numeric per-root cap `C_root` in TON at genesis. Revenue above the cap is carried forward, not discarded or paid from an oversized root.
- Pass prices and sales volume are pool parameters, so the RFC cannot set one global TON scalar for every pool. Each pool must choose `C_root` from its revenue limits and lock both `C_root` and `B = 2 × C_root` before admitting members.

### 7.4 Same-asset uptime-only payout (R5, R6; D10, D13)

For epoch `e`, member `m` with verified up-slots `u_{m,e}` (0…288), pool total `P_e = Σ u_{m,e}`, available revenue `A_e = G_e + carry_{e-1}`, and payout budget `budget_e = min(A_e, C_root)` when `P_e > 0` and a root is approved (otherwise `budget_e = 0`):

```
payout_{m,e} = floor( budget_e × u_{m,e} / P_e )      (u128 integer math)
root_total_e = Σ_m payout_{m,e}
carry_e      = A_e − root_total_e
if P_e = 0:  carry_e = A_e
```

- The only per-member input is `u_{m,e}`, observer-verified up-slots after admission (§4.4). Traffic, client choice, node capacity, member age, bond size, probation or vesting status and any ramp or multiplier are **not inputs** (R6).
- The claim contract is funded exactly `root_total_e`, with `root_total_e ≤ budget_e ≤ C_root`. Excess revenue and integer-division dust remain in the treasury and are credited to the next epoch.
- If no root is approved during the window, no amount is paid and `carry_e = A_e`.
- A member's first paid epoch is the first epoch after activation. Slots before activation, including pre-admission observation, earn nothing because the node was not yet a member; after activation nothing is withheld or delayed.
- Penalties never alter this formula. A provable fault is handled only by bond slashing and removal (§4.4, O6).
- Payout is in the **treasury's own asset** (R5): no swap, no price oracle.
- Results are published as a **Merkle root** of `(pool_id, epoch, member, amount)`; members **pull** a one-time claim from the funded claims contract and pay the claim fee (D13). Claims do not expire; unclaimed funds remain locked.
- A one-epoch (24-hour) approval/challenge window opens with a root proposal; members may withhold approval for a root that does not match recomputed verdicts. The first root with `t` valid individual approvals becomes canonical for that epoch, but claims remain locked until the window closes. Anyone may submit two individually verifiable signatures from one member for distinct roots with the same `(pool_id, epoch, nonce)`; the contract verifies this equivocation and transfers that member's full bond to the pool treasury. This proves conflicting approvals, **not which root reflects truth**: the chain cannot verify "was up" (L8).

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
- **Probe.** Up to `m = 3` attempts spread across the remaining slot. Success = (a) a handshake on a client-facing cover profile (per DR-1) that authenticates the node's member key, using a **probe entitlement** that grants no traffic and creates no charge (R15), and (b) a signed challenge response bound to a fresh chain value (proves freshness without trusting local clocks). The v1 definition of "up" is *reachable and serving the handshake*. A real **egress canary** (does the exit actually forward?) is O8.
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
| Hit-and-run (join, earn, leave) | Unpaid observation before admission; admission cap; bond (equivocation only, separate from payout math) | An admitted member earns by uptime from its first epoch and may leave at any time; the attacker's cost is the unpaid observation period plus the bond's opportunity cost. No payout-side penalty exists (R6). Residual: L6 |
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
| Member connectivity and discovery | `iroh` for node identity, NAT traversal, relay and member gossip (D2); `pkarr`/Mainline for address lookup | Censored-network reachability and relay behavior; iroh does not face clients (RFC 0003 §3) |
| OSP core | Existing `osp-core` crate for transport-independent frames and session lifecycle | Adapters must provide authentication, transcript binding, wire encoding and recovery; the crate does not implement these |
| WebRTC covers (V-*) | `str0m` (sans-IO) or `webrtc` (webrtc-rs); TURN server for V-T | DTLS/STUN/RTP fingerprint fidelity to the cover model (O27); carriage reliability (O25) |
| HTTPS / HTTP/3 covers (H-*, Q) | `boring` (BoringSSL) or `rustls` for TLS; `quinn` for QUIC | Browser-identical ClientHello and QUIC Initial (O5, O27); probe behavior (O4) |
| Pool signing | FROST-Ed25519 for pool manifests and entitlement certificates | Resharing when membership changes (O7); treasury custody is separate (O2) |
| Payment rail | `tonlib-rs` (`tonlib-client`/`tonlib-core`) as the initial TON client candidate; it wraps `tonlibjson` | Native C++/CMake dependencies; validate node trust, finality and RPC behavior. The pure-Rust `tonutils` SDK is newer and its maintainer warns of limited maintenance; do not rely on it for custody without review |
| Encoding and storage | `minicbor` for deterministic CBOR signed structures; TON contract messages use TON's cell/TL-B/BoC formats | Enforce the signed-structure profile explicitly; canonical CBOR is not automatic. Persistence model is unspecified |
| Client networking | Local proxy first; TUN device and userspace stack only if TUN is selected (O18) | Platform leak behavior and implementation complexity |
| Runtime and operations | Tokio, structured logging, configuration and rate-limit libraries | Privacy-preserving logs and dependency review |

## 11. Phased validation plan

Each phase has exit criteria. A failed criterion changes the design (O#) rather than being waived.

| Phase | Goal | Work | Exit criteria |
|---|---|---|---|
| **0. Spec lock** | Settle decisions | Review of this RFC; resolve O1, O2, O6, D9; **O22 (budgets, panel, corpus, tie-break) before Phase 2**; choose spike order | Project maintainer signs off; open list triaged |
| **1. NAT & reachability lab** | Replace [U] with data | Linux network-namespace lab emulating easy, hard (symmetric) and CGNAT with UDP-blocked cases; iroh direct/relayed success matrix; small volunteer sample on real ISPs | Measured direct-vs-relayed rates per NAT pair; required reachable-member ratio (D5) set from data |
| **2. OSP semantics + cover profiles** | Produce the evidence for DR-1 and prove semantics are cover-independent | Compare the RFC 0003 §3 profiles under the predeclared lab method in RFC 0002 §5; test fingerprint fidelity, shaping, fault recovery, leaks and kill switches | DR-1 resolved by the RFC 0002 §5 rule (selected profiles, or none); no fail-open, no downgrade or new charge in fault-injection tests; probe behavior matches claims. **Does not claim anything about real national firewalls** |
| **3. Pool state & observation** | Validate §8 | Deterministic simulation of verdicts (k, θ) with churn, correlated outage and collusion; multi-node testbed; compare observed vs ground-truth uptime; define "up" incl. egress canary (O8) | Honest false-down < 1% under measured churn; forge/deny within the §8.3 model; probe-indistinguishability study (O9) |
| **4. Payment rail on a testnet** | Validate §7 | TON `PaymentRail` against a **testnet only**; Toncoin transfer → FROST entitlement → multisig-authorized payout root → proof-based claim; bond escrow and equivocation challenge; accounting and contract tests (claims sum equals funded root total ≤ `budget_e`, root cap, determinism, overflow/dust carry) | TON clock/finality and claim path validated; deterministic accounting; no real funds involved |
| **5. Maintainer-led security validation** | Security | Maintainer review of OSP/crypto composition and treasury/claims contracts; Sybil/collusion simulations; red-team of probing and enumeration | No unresolved high findings; funding limits for any later pilot defined separately |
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

### 13.1 Decision register

The project maintainer is accountable for each O# decision and owns all security reviews and evaluation approvals. No external review or sign-off is required.

| ID | Question or current decision | Owner | Needed by |
|---|---|---|---|
| O1 | **Decided:** TON and native Toncoin for the first pool; volatility accepted. Primary client market is Russia. Testnet reachability and payment behavior remain to be validated. | Project maintainer | Phase 0 |
| O2 | **Decided:** TON Core Multisig V2 holds treasury funds and authorizes root publication. A separate claims contract holds funded epoch balances, enforces the genesis-set `C_root`, verifies one-time Merkle claims, escrows bonds and has no claim expiry. | Project maintainer | Phase 0 |
| O3 | Secure-channel binding per cover profile: DTLS/TLS exporter binding of the OSP hello; exit authentication by manifest-pinned DTLS fingerprint or TLS key | Project maintainer | Phase 2 |
| O4 | Active-probe resistance without novel crypto: behave as the cover model toward unauthenticated peers (ICE credentials, decoy site, silent drop); applies to every profile | Project maintainer | Phase 2 |
| O5 | TLS fingerprint strategy for H-\* profiles; real web server in front for public members | Project maintainer | Phase 2 |
| O6 | **Decided:** each member posts the same fixed bond `B = 2 × C_root` TON, where `C_root` is the pool's maximum funding amount for one payout root, fixed at genesis. A one-epoch (24-hour) challenge accepts individually verifiable signatures for distinct roots with the same `pool_id`, epoch and nonce; the full bond is slashed to the pool treasury. Vesting, probation weights, ramps and other payout modifiers remain **rejected** (R6). | Project maintainer | Phase 0 |
| O7 | FROST resharing when the member set changes; stable `pool_id` | Project maintainer | Phase 4 |
| O8 | "Up" definition: add an egress canary | Project maintainer | Phase 3 |
| O9 | Probe indistinguishability from client traffic | Project maintainer | Phase 3 |
| O10 | Who pays for relay bandwidth under uptime-only payouts | Project maintainer | Phase 1 |
| O11 | Pool directory and stale-hint recovery without a coordinator | Project maintainer | Phase 2 |
| O12 | Paying from inside a censored network | Project maintainer | Phase 5 |
| O13 | **Decided:** minimum exit and abuse-handling policy is left to each operator; no mandatory legal-review gate. Liability remains unresolved (A10). | Project maintainer | Phase 0 |
| O14 | Multi-hop option | Project maintainer | Later |
| O15 | **Decided:** deterministic CBOR via `minicbor` for Rust signed structures; strict profile and tests required. TON contract messages use TON cell/TL-B/BoC formats. | Project maintainer | Phase 2 |
| O16 | Validate `n_min` and tune `t`, `k`, `θ`, `m`, seed timing, slot/epoch length and keepalive timers | Project maintainer | Phase 3 |
| O17 | Unlinkable payment→entitlement credentials | Project maintainer | Later |
| O18 | TUN mode in v1 or after proxy mode | Project maintainer | Phase 2 |
| O19 | **DR-1: which cover profiles** (RFC 0002 §6, RFC 0003 §6). B withdrawn. Undecided; decided by the matched evaluation and rule of RFC 0002 §5, after Phase 2 | Project maintainer | Phase 2 results |
| O20 | Stream recovery: RM0 (session resume, streams reset) or RM1 (explicit stream state, `T_hold`) for v1 (§6.9) | Project maintainer | Phase 2 |
| O21 | **Withdrawn** with Alternative B (RFC 0003); cover-model questions moved to O23 | — | — |
| O22 | **Maintainer approved** for A/B: retain E1–E3 and the tie-break, with the pre-registered panel/corpus below. **Re-approval needed** for cover profiles and the added multimedia-tunnel classifier (RFC 0002 §5) | Project maintainer | Phase 0 |
| O23 | Which cover models ship first and who maintains them (RFC 0003 §7) | Project maintainer | Phase 2 |
| O24 | Signaling for WebRTC covers without a coordinator; whether signaling-less media is a distinguisher (RFC 0003 §7) | Project maintainer | Phase 2 |
| O25 | Carriage reliability for V-M and its E4 count (RFC 0003 §7) | Project maintainer | Phase 2 |
| O26 | Shaper policy: two-way vs viewer mode, padding cost, call duration, idle behavior (RFC 0003 §7) | Project maintainer | Phase 2 |
| O27 | Fingerprint fidelity of Rust cover stacks against the chosen models (RFC 0003 §7) | Project maintainer | Phase 2 |

### 13.1.1 Phase 0 decisions and recommendations

Maintainer choices are recorded below. They do not waive maintainer-led security review of security-critical implementations or implementation validation.

| ID | Recommendation |
|---|---|
| O1 | Use TON and native Toncoin for the first pool, accepting price volatility. Keep implementation and all treasury activity on TON testnet until wallet/RPC access, chain time/finality, observer-seed behavior, fees and the complete payout path have been validated for the target market. |
| O2 | Use TON Core's Multisig V2 (`n` signers, `t` approvals) as the treasury, pinning the upstream code and making no custom changes. Its orders can perform arbitrary actions, so require reviewable order construction and signer confirmation. Use a separate claims contract for funded per-epoch balances, one-time Merkle claims and bond escrow. Enforce one contract-fixed nonce and one root per `(pool_id, epoch)`, a per-root funding cap `C_root`, and no claim expiry. Include individually verifiable approval signatures so equivocation can be proven; do not expose arbitrary withdrawal actions. |
| O6 | Set the same fixed bond for every member of a pool to `B = 2 × C_root` TON, with `C_root` configured at pool genesis as the maximum amount funded for one root. Since pass prices and sales volumes are pool parameters, there is no justified global TON amount; lock each pool's numeric `C_root` and `B` before member admission. The 2:1 bond-to-root-cap ratio is a simple individual-slash floor, not protection against a colluding quorum. Lock the bond through the member's final challenge window. During the one-epoch (24-hour) window, anyone may submit two valid, individually verifiable signatures from the same member for distinct roots with identical `(pool_id, epoch, nonce)`; the contract slashes the full bond to the pool treasury. The first accepted root remains canonical; proof establishes equivocation, not which root is true. |
| O13 | Leave minimum exit and abuse-handling policy to each operator; impose no mandatory legal-review gate. The RFC does not claim that operator liability is solved. |
| O15 | Use RFC 8949 §4.2 deterministic CBOR with `minicbor` for signed Rust structures. Prefer versioned fixed-array layouts with explicit field order; require shortest integer encodings and definite lengths, and disallow floats and tags. Reject trailing data and non-deterministic encodings before signature verification; add golden vectors. If a signed structure uses maps, enforce deterministic key order and reject duplicate keys. TON contract messages use their own cell/TL-B/BoC serialization. |
| O22 | Retain E1–E3 and the existing eligibility/tie-break rule. Freeze a panel of (1) protocol/handshake fingerprint rules, (2) fixed DPI rules, and (3) a statistical flow classifier using packet direction, size and timing only. Use separate training and held-out captures split by full session, endpoint pair and network condition. Use at least 300 independent tunnel sessions per alternative/workload/condition and at least 299 independent benign controls per workload/condition; 299 controls bound a 0% observed false-positive rate below 1% at one-sided 95% confidence. Set any larger sample size before data collection using a power analysis; report a failing observed rate rather than extending or tuning the held-out sample to pass. |
| D9 | Retain `k=8`, `θ=5`, `m=3` as the v1 proposal. Validate against measured churn, correlated failures and collusion in Phase 3; do not describe the current binomial model as field evidence. |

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
| L18 | A cover caps throughput and traffic shape at what its population does; a video-call cover cannot carry bulk transfers at line rate undetectably (RFC 0003 §4) |

### 13.3 Risk register (top items)

| Risk | Likelihood | Impact | Response |
|---|---|---|---|
| Cover profile blocked or classified faster than shipped | High | High | Keep profile and model replacement independent of pools and payments; models are data (RFC 0003 §5); profiles decided by RFC 0002 §5 evidence; plug-in slot (C3) |
| Cover model drifts from its upstream (browser or app update) and becomes a unique fingerprint | High | High | Named model owners and update cadence (O23); fidelity tests (O27) |
| Cover itself blocked or throttled nationally (e.g. a call service) | Medium | High | Imitate generic browser WebRTC or HTTPS, not a single restricted app; multiple profiles |
| Observation gamed by probe-aware members | Medium | High | O8, O9; Phase 3 study |
| Operator legal exposure deters members (A10) | High | High | O13 |
| Sybil flood dilutes honest members | Medium | High | §9; admission and economics |
| Treasury custody bug | Low–Medium | Critical | O2; maintainer-led security review; testnet-only until Phase 5 |
| Reachable-member shortage | Medium | Medium | D5; Phase 1 data |
| Dependency immaturity (young TUN/stack crates, unstable iroh features) | Medium | Medium | Spikes; pin versions |

### 13.4 Evidence limits

The cited studies and library documentation do not establish that any cover profile works against real censorship or that the proposed Rust integrations are suitable. No cover-profile prototype, NAT success measurement, failover measurement or external security review exists. Budgets and observer parameters are proposals, not measured results; chain-specific claims remain open under O1.

## 14. References

- Wu et al., *How the Great Firewall of China Detects and Blocks Fully Encrypted Traffic*, USENIX Security 2023 — https://www.usenix.org/conference/usenixsecurity23/presentation/wu-mingshi
- Alice et al., *How China Detects and Blocks Shadowsocks*, IMC 2020 — https://gfw.report/publications/imc20/en/
- Frolov & Wustrow, *The use of TLS in Censorship Circumvention*, NDSS 2019 — https://www.ndss-symposium.org/ndss-paper/the-use-of-tls-in-censorship-circumvention/
- OONI et al., *Iran technical multistakeholder report* (Sep–Oct 2022) — https://ooni.org/post/2022-iran-technical-multistakeholder-report/
- OONI, *Russia blocks amid the Russia-Ukraine conflict* (Mar 2022) — https://ooni.org/post/2022-russia-blocks-amid-ru-ua-conflict/
- hyperion-cs, *[Russia] Censor has a new method of blocking*, net4people/bbs#490 (Jun 2025) — https://github.com/net4people/bbs/issues/490
- Bocovich et al., *Snowflake, a censorship circumvention system using temporary WebRTC proxies*, USENIX Security 2024 — https://www.usenix.org/conference/usenixsecurity24/presentation/bocovich
- Barradas, Santos & Rodrigues, *Effective Detection of Multimedia Protocol Tunneling using Machine Learning*, USENIX Security 2018 — https://www.usenix.org/conference/usenixsecurity18/presentation/barradas
- Xue et al., *Bypassing Tunnels: Leaking VPN Client Traffic by Abusing Routing Tables*, USENIX Security 2023
- Tailscale, *How NAT traversal works*
- iroh and iroh-relay documentation and READMEs; pkarr README; ZF FROST README; gotatun README
- TON, *The Open Network* — https://ton.org/
- TON Core, *Multisignature Wallet V2* (including Zellic and Trail of Bits audits) — https://github.com/ton-blockchain/multisig-contract-v2
- TON Core, *Reference TON contracts* (Acton/Tolk Multisig V2.1 status) — https://github.com/ton-blockchain/acton-contracts
- STON.fi, *tonlib-rs* — https://github.com/ston-fi/tonlib-rs
- *tonutils* Rust SDK — https://github.com/lapismyt/tonutils-rs
- `minicbor` documentation — https://docs.rs/minicbor/
- RFC 8949 §4.2 (deterministic CBOR); TON cell/TL-B/BoC documentation
- Rust crate and protocol documentation referenced in §10; verify specific versions and APIs when dependencies are selected
- RFC 9591 (FROST) [K]
