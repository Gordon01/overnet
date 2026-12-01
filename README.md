# Overnet

Overnet is a proposed decentralized VPN architecture built around community-operated
exit nodes. It is designed for nodes behind NAT and does not require a dedicated
central coordinator.

## Architecture

- **Pools** are groups of exit nodes. Clients choose a pool; paid pools collect
  crypto payments and distribute the same asset to members according to
  observer-verified uptime. Free pools are also possible.
- **OSP** is the client-to-exit session protocol. It never appears on the wire:
  it runs encrypted inside widely used cover protocols, such as WebRTC video
  calls or browser-like HTTPS, so traffic is not an unknown protocol to DPI.
  Which cover profiles to ship is still open.
- **Discovery and connectivity** use invites and decentralized address lookup.
  Direct connections are preferred where possible; optional relays can forward
  encrypted traffic when NAT prevents a direct connection.

Overnet is single-hop: an exit can see the client's address and destination.
It does not promise anonymity or connectivity through every censored network.

The architecture is still a proposal, not a deployable service. The repository
currently contains transport-independent OSP core types and a session lifecycle;
the pools, payment flows, transports and daemon remain to be implemented.

Read the [architecture RFC](docs/rfcs/0001-overnet-architecture.md) for the
design and open questions, the [cover protocols RFC](docs/rfcs/0003-cover-protocols.md)
for wire camouflage, or the [glossary](docs/rfcs/glossary.md) for terms.
