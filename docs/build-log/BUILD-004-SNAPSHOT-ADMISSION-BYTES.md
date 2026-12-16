# Build 4: defer the native snapshot copy past admission checks

Previously constructing the exact immutable range copied bytes even
when quotas later rejected the task or the submission was a replay.
Snapshot validation now borrows only the bounded window. New accepted
tasks own a private copy; byte and metadata equality for replay is
unchanged, and no path, provider or protocol interface was introduced.

VPS stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-snapshot-borrow`:
`sh ci/check.sh` on Rust 1.85.0, Git stubbed, exit 0. Formatting,
strict Clippy, all 68 tests across 12 suites, locked offline release
passed. The additional unit test confirms that the proposal borrows
the precise source window, the accepted copy is independent, and
same-byte and changed-byte replay comparisons remain exact. Existing
scoped, exhausted-quota, and revocation tests still pass.

Changed only `src/tasks.rs` blob `9c81d2d0caeeab0a21ecf05b20b29869c680bbae`,
SHA-256 `9481ef7c2a719c47a88c34523756e691a2c5294fe08921f15d7e9a915f0bc4fd`.
The published parent `ca2c8b0210923e8dff9f0b45fe6fc926324cfcea` adds a standalone Terminal
fixture change; the VPS core check does not consume that fixture.
No GitHub Actions run, production qualification or deployment.
