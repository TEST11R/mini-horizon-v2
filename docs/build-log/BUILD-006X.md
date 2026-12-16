# Build 6X — confirm a live queued fence with an atomic SSDB witness

Baseline: `2b540787ce6c406e1981adbb1208abde6171cb72`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The live fixture uses the existing typed SSDB Commit operation to update
the queued fence and insert its witness in the same transaction. The
fixture owns the witness row and uses only Insert for that row. The
witness binds the exact task scope, current epoch, expected revision,
write request ID and new attempt. A scoped read of the witness supplies
the written revision. An independent read of the queued row must match
that revision and fence for Mini Horizon to confirm the write.

The live service passed both the positive confirmation and the rejection
after a later same-value rewrite advanced the task row revision. The
commit generation is used only as an acknowledgement. The durable witness
layout and trusted append-only writer are fixture assumptions. Production
still needs an authorized witness schema, key allocation and enforcement
of insert-only custody. The test grants no task admission or dispatch.

Executed locally: Rust 1.89.0 `sh ci/check-ssdb-service.sh PATH --live`
passed both upstream checks and both live service tests. Rust 1.85.0
`sh ci/check.sh` passed format, Clippy, 51 tests and locked release.
