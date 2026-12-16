# Build 5 follow-up: fence exact quarantine installations

Parent: `f36e0ec50a132b62c4e9aa1367a3561b6d1b5ce8`.

Re-staging identical bytes is idempotent only while that installation still
exists. Removing and re-staging the same coordinates creates a new opaque
handle. A stale or foreign quarantine handle cannot verify, remove, or
withdraw observations for the new installation. Withdrawal closes the
observed channel on next access; it does not claim to stop a process.

Rust 1.85.0 `sh -x ci/check.sh`: format, lint, 50 tests and locked offline
release passed. Tests cover a distinct quarantine, same-coordinate restage,
stale health preparation and withdrawal, and rejection with channel closure
after withdrawing the actual installation. Linux probes used only a
preconnected socketpair, not a launched provider or verified OS isolation.
