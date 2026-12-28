# Node AMF routing and ANP hold

AI work, NOT RELEASE, not independently reviewed by a human specialist.

The standalone adapter crate at 7ed30ff0a466b8ef1f992ce3248a7f372b8ca93c wraps mh-anp and mh-profile from TEST11R/mini-horizon 8c6eac00625513edde083085932838b2d23b0104. It uses the same anp-core revision as mh-anp, TEST11R/arcum-protocol-build d1d754c1c2b9490b78da8b6db2d8d20629683f0c. The standalone manifest keeps the upstream AWS-LC dependency out of the V2 core build.

## Host integration

Construct NodeFabric from the operator's pinned local endpoint, configured peer AMFs and optional Arcum Horizon master. NodeFabric::propose returns metadata only. Local has no remote candidates. A peer proposal is direct from local node AMF to peer node AMF. ArcumHorizon resolves the separate master for federation coordination. An unknown or unavailable peer never falls back to the master or to local execution.

The host must still verify identity, catalogue freshness, canonical Guard and destination effects. Neither discovery nor master coordination authorizes forwarding. No transport activation flag is provided. The canonical release gate is false, the identity binding is unfrozen and the production profile returns HybridUnwired. The upstream in-process draft stops at unreviewed proof. No relay, remote worker, peer or master connection was made.

## Verification

Run in this directory with read access to the pinned repositories.

```sh
cargo build --locked
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Rust 1.89 passed all three tests and strict Clippy using the pinned source copies via local Cargo source replacement. The tests use documentation-only candidate addresses and never open a socket. Remote delivery still requires qualified upstream transport, a reviewed identity binding, authenticated host wiring and multi-host verification.

## Signed peer control in memory

AI work, NOT RELEASE, not independently reviewed by a human specialist.

PeerControl consumes NodeFabric and the canonical SignerSet, verifier,
LocalPolicy, SuiteAllowList and operator-selected discovery requests.
Use only the trusted canonical verifier and dedicated discovery capabilities.
The local operator must explicitly enroll each peer and the separate
Arcum Horizon master and bind each role to its own endpoint and capability.
A received record cannot supply these bindings. The adapter checks the
publisher and full ordered candidate list, then uses canonical LoopbackPeers
for authorization and sequence handling. Observation checks the live
capability, signer and time again. A proposal or observation is metadata
only. Neither grants AMF effects or starts a connection. Admission and
replay state are scoped to this instance. No restart durability is claimed.

The signed test uses the pinned anp-keys-aws-lc volatile provider for
disposable Ed25519 and ML-DSA-65 keys and canonical signing and verification.
It exercises separate master and direct node roles, failed proof, validity,
candidate substitution, pending authentication, stale sequence, signer and
capability revocation. Four tests and strict all-target Clippy passed on
x86-64 Linux. No socket was opened. The original mh-anp HOLD and V2
canonical-runtime/anp-control wrapper remain unchanged.

The test dependency requires zeroize 1.9.1 in this standalone adapter lock.
The AMF/SSDB pin is unchanged. Combining those graphs, reviewed ANP
identity binding, a qualified application stream and cross-host operation
remain unverified. Canonical ANP_READY remains false.

## Independent signed-control qualification on ERA ARM64

Source 66e3fd3958d3c3b66c58399c1db1127a35366a7e, tree
8e474b8bd6a002a4c0e5689ef46ab3945749dfab, was freshly fetched
and tested with the exact original Mini Horizon checkout
8c6eac00625513edde083085932838b2d23b0104 (tree
9fdbc999709691d15a666399bd7a547f1b278b25). All sixteen files in the
pinned canonical anp-keys-aws-lc package were recovered through the
authorized private repository connector and their Git blob identities
verified. The independent canonical anp-core pin stayed
d1d754c1c2b9490b78da8b6db2d8d20629683f0c. Only local directory-source
manifest normalization (workspace inheritance) was used. The standalone
lock's exact public zeroize 1.9.1 archive was checksum verified against
e13084392c5e4bc371903e2935a5eaeed24905a7511356b883835e18a78f6879.
No source or lock pin was changed and no private dependency was published.

Rust 1.89, locked offline, ARM64: all three ordinary control tests and
the canonical signed discovery integration test passed. Native signed
Ed25519/ML-DSA peer/master validation used the pinned provider;
strict all-target Clippy passed. No remote socket, delivery or
application-stream test was performed. No production signer, durable
replay reconciliation or combined AMF/ANP dependency qualification is
claimed. Canonical ANP_READY remains false.
AI work, NOT RELEASE, not independently reviewed by a human specialist.
