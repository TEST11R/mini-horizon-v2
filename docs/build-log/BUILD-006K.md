# Build 6 follow-up: exact queued recovery fence on native SSDB

Parent: `4d5734b4008de8c3aae7e3f17067e417a832f567`.

A scoped recovery plan can propose a new attempt fence only for a fresh
read of the exact queued row in the current epoch and at the original row
revision and attempt. Any prior reservation or dispatch remains unsafe to
requeue even if a later row looks queued. The output is only a compare-and-set
condition. Even a committed fence does not authorize execution: enrollment,
scope, grant and new admission still have to be established independently.

The fixture mapped that condition to file-backed SSDB at exact upstream
`8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`. Actual native compare-and-set
preserved the queued state and advanced the fence, reopened with the new
fence, replayed its original receipt, and rejected a different request using
the stale row version. The row encoding is a fixture, not the production schema.
No service was enrolled and no operation was dispatched.

- Rust 1.85.0 `sh -x ci/check.sh`: format, Clippy, 45 tests, locked release.
- Rust 1.89.0 `sh ci/check-ssdb-storage.sh PATH_TO_EXACT_SSDB_SOURCE --crash`:
  22 tests, including four exact upstream crash cases. Zero failed or ignored.
