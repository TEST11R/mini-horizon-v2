# Build 4D: atomic native budgets and exclusive expiry

Parent: `371b3a1fb6c0d74b7b0afc52bc6a600d51c8ab7d`.

Host admission can now reserve CPU, allocatable memory and target-volume
storage in one change. Nonzero requests against unknown capacity are denied;
overflows and saturation never consume partial capacity. Cancellation and
deadline completion release every dimension once. Automatic detection still
measures CPU concurrency only; the other dimensions remain unknown unless
supplied through the trusted host-capacity interface. This is bookkeeping,
not enforcement of OS resource limits.

The task queue no longer accepts a duplicate at or after the same exclusive
deadline used by collection. An uncollected record still protects its
idempotency key, but cannot issue another ticket after the retry window.
Deterministic tests cover the deadline boundary, unknown memory/disk,
overflow/saturation, no partial charge, and budget recovery.

Local Rust 1.85.0: `sh -x ci/check.sh`; formatting, Clippy with warnings denied,
locked offline tests (18 passed, none failed/ignored), and locked offline
release build all exited zero. No reliance on GitHub Actions.
Next: qualify live environment resource probes and in-memory restart/traces;
keep production, subprocess execution, and remote workforce unavailable.

Published: `23cea01a6fd21187a62a42ea950c0d700ec7397e`.
