# Build 4E: authorized progress and tenant task budgets

Parent: `23cea01a6fd21187a62a42ea950c0d700ec7397e`.

The single-driver native queue records at most three progress entries: queued,
started, and terminal. A cancelled or expired queued task never gets a started
entry; a failed result authorization leaves no output. Both snapshots and
progress use fresh exact access checks. Added a tenant retention ceiling
alongside the existing app and global ceilings. The scopes bound metadata
retention, not operating-system process quotas.

Local Rust 1.85.0: `sh -x ci/check.sh` exited zero for formatting,
Clippy, locked offline tests (18 passed, zero failed/ignored), and release.
Fixture checks progress order, cross-app denial, cancellation and retained
result revocation. The queue is intentionally in-memory, serialized, and
restricted to one fixed built-in operation. No Auth/AMF, remote worker, OS
isolation or restart recovery qualification is claimed; fresh runtime handles
reject earlier tickets. Native CPU is discovered; RAM/disk are explicit
trusted-input budgets or unknown, and any nonzero demand against unknown
capacity is denied.

The Build 4 local vertical slice passes. Next: Build 5 package admission then a
qualified isolated provider host. Do not start external provider code until
artifact verification, explicit authority and OS confinement are verified.

Published: `0ab17d16f16746825e96b2c6aee92523691bf2dc`.
