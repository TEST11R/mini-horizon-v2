# Canonical ANP draft control binding (WRAP/HOLD)

AI work, NOT RELEASE, not independently reviewed by a human specialist.

This opt-in crate recovers the original Mini Horizon mh-anp wrapper
from TEST11R/mini-horizon commit
8c6eac00625513edde083085932838b2d23b0104, crates/mh-anp.
The original implementation and tests are preserved (verified equal after
Rust 1.89 rustfmt normalization); the standalone manifest pins canonical
anp-core revision d1d754c1c2b9490b78da8b6db2d8d20629683f0c and links the
V2 foundation. The original unused mh-contracts dependency is replaced by
that V2 dependency. The appended V2 management observation and diagnostic
do not replace canonical framing, pinning, negotiation or signatures.

This is an isolated, explicitly built control-only compatibility crate,
not another daemon, transport, policy authority or remote executor.
It does not alter the existing Mini Horizon/AMF dependency graph.
NativeHost remains the only V2 placement. The original wrapper stops
before unreviewed proof and the canonical gate is closed, so remote route
readiness is always false. Any future canonical release change causes
the current diagnostic to refuse rather than opening a route implicitly.

The ANP repository current main
55ee28ca5fd86043597c435e3f8d1b4ceb2bfdf7 was also inspected: its
ReleaseGate::ANP_READY remains false. The newer exporter-bound QUIC
control-only checkpoint has no application stream permit and its known
exact zeroize 1.9.1 vs AMF vendored libssdb 1.8.2 dependency conflict
has not been qualified. This crate links only the original pinned
anp-core revision and does not override those pins.

## Build and inspect

From this directory with authenticated access to the pinned canonical
source and locked dependencies:

```sh
cargo test --locked --offline
cargo clippy --locked --offline --all-targets -- -D warnings
cargo build --locked --offline --release --bin anp-control-status
target/release/anp-control-status
```

ERA ARM64 Rust 1.89: 47 exact canonical source blobs were verified from
the authorized repository, original vendored registry equaled canonical
workspace registry, all 3 tests passed and strict Clippy passed.
The optimized local diagnostic executed successfully, SHA-256
81f6d42028d14b01c23bfb51fed0b2773c2ca8e3e6ac061ea7015d1f2a983cc0.
It returned actual linked revision d1d754c, linked=true,
draft_control_in_process=true, and false for canonical_ready,
transport_opened, identity_binding_frozen, proof_reviewed and
remote_route_ready; default_placement=native_host.

No connection to a remote node or Arcum Horizon master, no ANP transport,
no live panel or service was opened or changed. The next cross-host step
requires an upstream-qualified canonical peer identity and application
stream contract, compatible dependency qualification and authorized
environment. A linked control proof is not remote execution authority.
