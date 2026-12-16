# Build 5L — bind the isolated fixture to the kernel health peer

Baseline: `59a80b2a989ccd2f025f08e640522040a2bde3c9`.

`sh ci/check-provider-isolated-peer.sh` compiles the checked-in static
fixture and mounts one private health socket alongside the fixture in
Bubblewrap. The child checks the existing filesystem, network and hard
resource-limit assertions before connecting. It runs as PID 1 in the
private PID namespace for this single-process lab. The parent takes the
outer PID from Bubblewrap's separate launch metadata pipe. The child checks
that the metadata descriptor is closed before it connects. The Rust health
channel checks kernel PID, UID and GID, rejects wrong-PID and wrong-UID
expectations, and accepts the exact child's reply.

On disposable local Linux, Rust 1.85.0 and Bubblewrap 0.12.0:

- `sh ci/check.sh` passed formatting, Clippy, 51 tests and locked release.
- The unchanged `sh ci/check-provider-isolation.sh` and
  `cargo run --locked --offline --example provider_peer_lab` both passed.
- The combined probe passed with the same child performing both checks.
- `sh ci/check-reproducible.sh` compared the locked release outputs across
  two source paths.

The next gate is to bind a verified quarantine installation to the launched
child and authorize health observation through the package supervisor.
Provider activation and a production launch API remain open. Build 6M
records the separate srv22075 loopback failure and pinned live SSDB result.
