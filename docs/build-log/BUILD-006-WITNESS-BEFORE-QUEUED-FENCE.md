# Build 6: scoped witness check before queued recovery fence

Base `670b682dccb91e32f29f899f304544bf97fcea96`.

A witness-aware caller can now refresh independently authenticated dispatch evidence before proposing a queued recovery fence. A matching unresolved dispatch, unreadable evidence, or invalid scope prevents the proposal. Existing native compare and separate post-write observation remain mandatory; no proposal authorizes retry or dispatch.

- srv22075: Rust 1.85.0 `sh ci/check.sh`, locked/offline and Git disabled, exited 0: formatting, strict Clippy, 77 tests in 12 suites, and optimized release. The new exact regression is `fresh_witness_is_checked_before_proposing_a_queued_fence`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-witness-before-queue-fence`, logs `.build-tools/ci-dot-witness-before-queue-fence/{output,exit}`.
- Disposable file-only SSDB: Rust 1.89.0 `sh ci/check-ssdb-ordered-local.sh <pinned-ssdb-source>` exited 0 with 190 verified pinned files and three selected passing cases. A real scoped signed late witness blocked the proposal with the row unchanged; reader revocation returned explicit unavailable. The earlier post-fence and audit cases still passed. No live socket service, provider process, or Terminal production access was tested. Selected case: `v2_signed_ordered_witness_guards_one_exact_terminal_write`, plus typed append digest and ordered reader membership/revocation cases.

Exact Git blobs:
- `src/recovery.rs`: `2c57cf8c8e64b82d3b1b02ddac07449be6990d6d`
- `ci/fixtures/ssdb_signed_ordered_witness.rs`: `47184db91439cff301ef3af95cc4e5b2add54a72`
- `tests/recovery.rs`: `fcff5ba337e2ceea507ee8aea43fa7c6176444e2`
