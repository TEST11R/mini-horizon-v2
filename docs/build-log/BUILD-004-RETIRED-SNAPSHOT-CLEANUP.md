# Build 4: discard captured bytes on app retirement

Objective: free queue-owned bytes once the verified app's deployment
revision is fenced, without freeing a live reservation improperly or
disposing of its task and idempotency records early.

- `src/tasks.rs` (tested blob `3456d4058c60a255c9df31fc8439b768d9e84581`):
  the exact old revision retains a snapshot tombstone rather than bytes
  and digest after retirement or replacement. Successful cancellation,
  or an already-terminal state, precedes discard. Failed reservation
  cleanup remains tracked. Already delivered bytes cannot be recalled.
- `tests/local_runtime.rs` (tested blob `a7d60638d213ed86e120de27bc749643434b7368`):
  a wrong identity cannot retire the app or release capacity. Exact
  retirement cancels the pending reservation, denies old readback and
  completion, and lets an independently authorized app use the full
  configured 1 KiB budget and read its own result. This is a synthetic
  local test, not a live product call.
- `sh ci/check.sh`, Rust 1.85.0, exit 0 on srv22075: formatting,
  strict Clippy, all 67 tests across 12 suites and locked offline
  release. No tests skipped or failures reported. Exact source stage
  `/mnt/arcum-lab/mini-horizon-v2/dot-build-retire-snap`.
- Previous source revision `5f883fd7e737a11f94cb9ea9cd10dd8dafd3a3e3` also passed
  `sh ci/check-reproducible.sh`, Rust 1.85.0, locked offline
  with Git stubbed. Byte equality from two clean roots:
  `libmini_horizon_v2.rlib` SHA-256
  `4019aacf5777fcc4ec2cad3f163dffa82c95090262a8ec5944d5115ef0aa96ee`;
  `examples/provider_peer_lab` SHA-256
  `001444007d09b1127e76053476ecdaa441c0256aa3a00396a587a80b9802e738`.
  These hashes apply to the parent, not to the cleanup build.

No strict provider, live SSDB service, deployment, or GitHub Actions
run. Continue on the authentic Terminal app and Ship admission
boundary and the trusted capture handoff with separate qualification.
