# Build 6N — read restored data through fresh SSDB enrollment

Baseline: `4e264a36b90ff5618afff03ef425e71de981755c`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The disposable live probe now calls the pinned `deploy::reconnect` API after
backup and restore. The freshly enrolled client has the same building, flat
and table, a higher epoch, and new principal and read/write delegations.
The test restarts the actual service and reads the exact stored row bytes and
revision over the restored socket. Sending the old endpoint scope and
enrollment to the restored socket returns `Error::Rejected`. A stale compare
through the fresh enrollment also returns `Error::Rejected`, and a separate
read confirms the row was unchanged. The other enrolled client still sees
a missing row in its own scope.

Executed on disposable local Linux with no production data:

- Rust 1.89.0 `sh ci/check-ssdb-service.sh PATH --live`: desk and guardian
  built from the manifest-pinned inputs, both upstream checks passed, and the
  extended live enrolled-client test passed.
- Rust 1.85.0 `sh ci/check.sh`: format, Clippy, 51 tests and locked release.

This qualifies the canonical restore/reconnect path in the live fixture.
The Mini Horizon native recovery adapter still needs to bind these verified
observations to its own task rows and exact write receipts.
