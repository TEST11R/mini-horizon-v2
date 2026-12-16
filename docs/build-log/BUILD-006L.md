# Build 6 follow-up: confirm a queued recovery fence with two observations

Parent: `b1bf51135ae8a4662dbd2275cac50b85dddaff9f`.

A queued fence is accepted for reconsideration only from the exact committed
CAS request and a fresh queued row with matching scope, epoch, row revision
and fence. Prior receipts, late row writes, restore epochs, missing rows, and
protocol or timeout outcomes cannot confer admission. No task is rerun or
authorized by this check.

The pinned native store at `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90` preserved
the original receipt after a later write and restore. A same-value rewrite
changed the row revision and invalidated confirmation; the old receipt was
also barred in the new epoch. In the raw-store fixture a write sets row
version to its commit generation. The distinct libssdb typed client fixture
does not infer a row version from a commit generation; it requires a versioned
read from the same pinned scope, read/write delegation and profile with a
separate request identity. The service and production row parser are not
started or qualified by these tests.

- Rust 1.85.0 `sh -x ci/check.sh`: format, Clippy, 49 tests, locked release.
- Rust 1.89.0 `sh ci/check-ssdb-storage.sh PATH --crash`: 22 native storage
  tests, including four exact upstream SIGKILL cases.
- Rust 1.89.0 `sh ci/check-ssdb-client.sh PATH`: 15 pinned client/fixture
  tests. All passed with no ignored tests. No live socket or production data.
