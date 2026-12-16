# Build 4: native host reservation accounting

The trusted local embedding can read aggregate CPU admission ceiling,
memory/storage budgets, active reservations, and committed allocation
totals. Unknown limits stay unknown. No application-facing method was
added and the snapshot is not OS resource measurement, tenant task
disclosure, or a remote-worker record.

On srv22075 using Rust 1.85.0 `sh ci/check.sh` exited zero: format,
strict Clippy, 61 tests across 12 suites, and release all passed locked
offline. The new regression checks that saturation and a foreign handle
cannot change totals, then confirms cancellation and late completion
release all dimensions. The exact-resource integration verifies a
single live reservation on start and zero after completion.

A separate on-disk search tried nine already present SSDB development
source candidates with the canonical fixture manifest. All were
refused at the Cargo.lock pin; no source was substituted, transferred,
or started. This does not change the live SSDB or provider isolation
gates. No production or Terminal enrollment state changed.
