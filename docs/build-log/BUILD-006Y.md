# Build 6Y — reconstruct live fence evidence after restart

Baseline: `99c8405042377151fa97ddaad1333e4b00720eb4`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The live fixture drops the original write result and receipt before
restarting the service. It retains the exact requested write for
comparison. After restart, it authenticates a fresh read of the
insert-only witness and another read of the queued row. The witness
supplies the written revision and the recovery guard confirms the fence.

A separate commit then attempts to modify the queued row while inserting
at the occupied witness key. The pinned service rejects the entire commit.
A fresh read confirms that the task revision and attempt stayed unchanged.
A later same-value write advances the task revision and invalidates the
reconstructed receipt. The writes and witness use disposable fixture
identities. Production still requires a qualified policy that enforces
insert-only witness custody, plus allocation and recovery of the exact
request identity.

Executed locally: Rust 1.89.0 `sh ci/check-ssdb-service.sh PATH --live`
passed both upstream checks and both live service fixtures. Rust 1.85.0
`sh ci/check.sh` passed format, Clippy, 51 tests and locked release.
