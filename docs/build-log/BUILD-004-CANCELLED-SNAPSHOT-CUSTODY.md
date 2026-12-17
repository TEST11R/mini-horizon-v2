# Build 4: cancelled native snapshot custody

Base `e3d866b1b19dcc02de2cd185a89a0aaafd843719`.

Cancelling an authorized native snapshot task now drops its queue-owned bytes without losing the retry fence. A private typed fingerprint compares any resubmission: identical input returns the same cancelled task, changed input conflicts, and neither returns bytes. A distinct authorized request can use the freed memory. This does not reclaim bytes already delivered or prove external cancellation.

On srv22075, Rust 1.85.0 `sh ci/check.sh` exited 0 with locked offline dependencies and Git disabled: formatting, strict Clippy, 78 tests across 12 suites, and optimized release. The extended bounded-byte result test independently exercises the byte limit with a spare task record. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-cancelled-snapshot-custody-v2`; logs `.build-tools/ci-dot-cancelled-snapshot-custody-v2/{output,exit}`. The original fixture run exhausted task records as well as byte capacity; the passing version adds one test-only slot to demonstrate the actual byte budget before and after cancellation. No production limit was raised. Product Terminal mode tests are not claimed for this change.

Exact Git blobs:
- `src/tasks.rs`: `1e0fe46534a38c63e6a3150494edcddca1f36a88`
- `tests/local_runtime.rs`: `96efbfeb9c4f66afbce455ac0e925fd0e413d075`
