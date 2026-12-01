# Overnet glossary

Terms used in [RFC 0001](0001-overnet-architecture.md), [RFC 0002](0002-osp-transport-selection.md) and [RFC 0003](0003-cover-protocols.md), ordered from most to least central. `§N` refers to RFC 0001 unless prefixed with `0002` or `0003`.

| Term | Meaning | Defined in |
|---|---|---|
| **Pool** | A cluster of exit members that sells access, holds one treasury in one asset and pays members by uptime. Identified by `pool_id` | §4.1 |
| **Exit member** | A node operator's daemon (`overnetd`) admitted to a pool; forwards client traffic to destinations. The only network role besides the client | §3.1 |
| **Client** | End-user software (proxy or TUN) that pays a pool and tunnels traffic through its exits | §3.1, §7.1 |
| **OSP** | Overnet's client↔exit session semantics. Never visible on the wire: it runs encrypted inside a cover profile chosen by DR-1 | §6, 0003 §1 |
| **Entitlement certificate** | Pool-signed pass (`pool_id`, entitlement key, validity window, payment ref) proving paid access. Presented, never spent | §7.1 |
| **Uptime (up-slot)** | A slot in which a member's verdict is *up*. The only input to payouts | §7.4, §8.2 |
| **Treasury** | The pool's on-chain account that receives client payments and pays members in the same asset | §4.1, §7.2 |
| **Observer** | A member sampled for a slot to probe a target member and sign a report | §8.2 |
| **Verdict** | A slot is *up* iff ≥ `θ` of the `k` assigned observers report success | §8.2 |
| **Slot / epoch** | 5-minute measurement unit anchored to the chain clock / 24 h accounting period (288 slots) | §4.1, §8.2 |
| **Payout root** | Merkle root of `(pool_id, epoch, member, amount)` authorized by the pool's `t`-of-`n` multisig; members make one-time pull claims | §7.2, §7.4 |
| **Threshold `t`** | Number of member signatures needed for pool actions (entitlements, manifests, payouts, admission) | §4.1 |
| **`pool_id` / pool key** | FROST-Ed25519 threshold group public key; signs manifests and entitlements | §4.1, §4.3 |
| **Manifest** | Pool-signed list of members, parameters, cover profiles and models, and minimum versions. Expires within 7 days | §4.1 |
| **Subset manifest** | ~8 members chosen per client, with Merkle proofs to the signed manifest | §5.2 |
| **DR-1** | The undecided choice of primary and fallback cover profiles (O19); formerly A or B | 0002 §6, 0003 §6 |
| **Cover protocol** | A widely used protocol (WebRTC call, HTTPS, HTTP/3) whose wire image carries OSP; Overnet owns no wire image | 0003 §1 |
| **Cover profile** | A cover protocol plus Overnet's carriage and shaper: V-M, V-D, V-T, H-R, H-D, Q, or the C3 plug-in slot; fixed before connecting from the manifest | 0003 §3, §6.5 |
| **Cover model** | The named real implementation (browser or app release) whose fingerprint and traffic shape a profile matches; versioned data | 0003 §4, §5 |
| **Shaper** | Per-profile policy fitting OSP traffic to the cover model's rate, sizes, timing and direction ratio | 0003 §4, §5 |
| **Alternative A / B** | Former DR-1 options: OSP over a standard transport / an Overnet-owned packet design. B is withdrawn; A is generalized to cover profiles | 0002 §1 |
| **Secure channel** | The cover's established construction (DTLS-SRTP, TLS 1.3 or QUIC-TLS) providing confidentiality and authentication beneath OSP | §6.2, §6.7 |
| **Session** | OSP state bound to the exit key and the entitlement key; identified by `SessionID` | §6.3 |
| **Resumption ticket** | Issued inside the channel; lets a session survive a cover-connection change to the same exit | §6.3, §6.9 |
| **Stream / datagram / frame** | Reliable proxied TCP flow / unreliable UDP flow / logical OSP packet | §6.3 |
| **Fail-open, downgrade, new charge** | Forbidden outcomes R13, R14 and R15: unauthenticated or direct traffic, a weaker session than the declared minimum, or a payment caused by a failure | §6.5 |
| **Failover** | Moving to another exit in the subset with the same certificate; in-flight flows are lost (L9) | §6.9 |
| **RM0 / RM1** | Recovery modes: session resume with streams reset / stream recovery within `T_hold` | §6.9 |
| **`PaymentRail`** | Abstract chain interface: payment verification, clock, randomness seed, payout publication, claims | §7.2 |
| **Free pool / paid pool** | Pool with self-generated access keys and no revenue / pool selling entitlements (default) | §4.2 |
| **Admission** | Unpaid pre-admission observation (≥ 3 epochs), then a `t`-of-`n` vote; the only gate before uptime pay | §4.4 |
| **Bond** | Fixed per-pool Toncoin amount locked by a member; slashed only for provable equivocation, never netted against payouts | §4.4, O6 |
| **Probe / probe entitlement** | Observer's authenticated handshake plus fresh challenge / a certificate that grants no traffic and costs nothing | §8.2 |
| **Invite blob** | Out-of-band bootstrap data: `pool_id`, manifest hash, member IDs and address hints | §5.2 |
| **Reachable peer** | A member that accepts inbound connections; may volunteer relay and rendezvous service | §5.1 |
| **Relay** | Any reachable party forwarding encrypted bytes when hole punching fails; never named in the protocol | §5.1 |
| **Required dedicated coordinator** | A fixed service the network cannot work without; forbidden by R1 | §5.1 |
| **Report collector** | Rotating member that gathers observer reports and proposes the payout root; output is recomputable | §3.1, §8.2 |
| **Issuer** | Any member that verifies a payment and coordinates FROST signing of one entitlement | §3.1, §7.1 |
| **Node identity / settlement key** | Ed25519 network key (iroh EndpointId) / separate per-member key for the rail | §4.3 |
| **Easy / hard NAT, CGNAT** | Endpoint-independent / endpoint-dependent mapping, and carrier-grade NAT; determine direct vs relayed paths | §5.3 |
| **Challenge window** | One-epoch approval period for a payout root; members may withhold approval or submit objective equivocation proof before claims unlock | §7.4 |
| **Dust** | Rounding remainder of an epoch's revenue, carried into the next epoch | §7.4 |
| **E1–E4** | Predeclared evaluation budgets: detection, interruption, goodput, review surface | 0002 §5 |
| **R# / A# / D# / O# / L#** | Requirement / assumption / proposed choice / open decision / stated limit | §0 |
| **[V] / [K] / [U]** | Verified for the RFC / background knowledge / unverified | §0 |
