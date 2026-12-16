# Build 6P — distinguish a persisted fence from a same-value rewrite

Baseline: `2871b20f558e2a86e787072c20bdfd4d81c4ee06`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The live service fixture now restarts the restored deployment after
committing the queued recovery fence. The authenticated client observes
the same queued state, attempt and row revision after restart. A new
request then rewrites the same value with a versioned compare; the next
read has the same attempt and a higher row revision. Both reads leave
confirmation at `MissingReceipt`. The fixtures use a bounded wake budget
of ten to accommodate the extra disposable requests across restart.

The pinned typed client reports a commit generation on mutation.
Its separate data response supplies the row revision of the read.
The native storage receipt binds a mutation digest and generation, and
the pinned ordinary client exposes no separate authenticated mutation
receipt with the written row revision. Task admission remains gated on
obtaining that exact evidence through a verified interface.

Executed locally: Rust 1.89.0 `sh ci/check-ssdb-service.sh PATH --live`
passed both upstream checks and the extended live test. Rust 1.85.0
`sh ci/check.sh` passed formatting, Clippy, 51 tests and locked release.
