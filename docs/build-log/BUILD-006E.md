# Build 6E: guard a new terminal write with the fresh scoped row

Parent: `604a0a379ef50f401196d78bbcde730ceb2e9544`.

A terminal update proposal requires the current enrolled scope's newly read
row, the exact dispatch, a matching committed receipt, and independently
confirmed closure. A later row revision, retired dispatch, or already terminal
row rejects the proposal. The guard returns only the conditions for an atomic
compare-and-commit; it does not mutate SSDB, retry effects, or disclose payloads.

Rust 1.85.0 `sh ci/check.sh`: formatting, Clippy, 34 tests (zero failed or
ignored), and release passed. The new test covers a successful exact guard,
missing closure, a changed revision, an already terminal row and a newer
attempt. No real SSDB engine or isolation/launch qualification was performed.

Published: `c2ce3ecb621d93f4369fbf8e0c86c7bcc96a6d87`.
