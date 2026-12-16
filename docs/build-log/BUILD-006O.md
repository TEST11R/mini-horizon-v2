# Build 6O — exercise the queued recovery fence over the enrolled service

Baseline: `fc2769e43652841e8bfe18dd49ca80c8c53998d6`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The live test compiles the existing Mini Horizon recovery planner and
contracts into the disposable pinned service workspace. A queued task
sample survives backup and restore, and the newly enrolled client reads
its exact row and revision. The recovery planner rejects the original
epoch and proposes a compare-and-swap in the reconnected epoch. The typed
SSDB client submits the fenced write while preserving the queued state.
A separate read observes the new fence and a higher row revision, which
invalidates the old plan.

The service returns a commit generation for the update. Confirmation
remains `MissingReceipt` until the adapter can supply an exact mutation
receipt with its written row revision. No task admission or dispatch is
exercised. The task columns are local to this disposable fixture. The
first enrollment's wake budget is seven for the seven planned operations;
the original default budget rejected the added sixth request.

Executed locally: Rust 1.89.0 `sh ci/check-ssdb-service.sh PATH --live`
passed the two upstream checks and the extended live test. Rust 1.85.0
`sh ci/check.sh` passed format, Clippy, 51 tests and locked release.
