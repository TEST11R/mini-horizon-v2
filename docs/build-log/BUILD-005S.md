# Build 5S — bound provider startup metadata to the authorized deadline

Tested on srv22075 from the verified `0ec6235` runtime source. A trusted
backend receives the exact original deadline from the authorized image
handoff. The lab backend checks it again immediately before spawn, reads
at most 4096 bytes of startup metadata with nonblocking deadline-bound
polling, and refuses late custody even after valid metadata. No isolation
flags or authority rules changed.

Rust 1.85.0 formatting, Clippy and 54 tests passed in
`/mnt/arcum-lab/mini-horizon-v2/dot-build-005s`. Regressions verified
that expired handoffs never spawn and that the metadata reader rejects
a stalled partial stream and an oversized reply, while accepting a
complete bounded stream. The Fleet command cap interrupted the combined
job at release; a guarded release-only follow-up succeeded with
`cargo +1.85.0 build --locked --offline --release`.
Library SHA-256: `39bd3aeb56a437755708d6bf8a5af79137fbdca9b441a04abd1f5b6ae105606e`.

These were offline and socketpair tests, not a new isolated provider
launch. The change also updates the source of the separate integration
fixture; its pinned combined SSDB run was not rerun in this batch.
