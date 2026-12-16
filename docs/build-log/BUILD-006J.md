# Build 6J: native terminal recovery receipt is not a second write

Parent: `2737adc45366ea86518bf5c8ce93a4ca30e93ccc`.

The native storage fixture now tests the successful path alongside stale-row
refusal. A V2 terminal guard supplies the fresh epoch and row version for a
native compare-and-set in disposable SSDB files. Recovery reopens the store;
retrying the same request and mutation returns the original generation
without applying another write. Reusing the request ID with changed bytes
fails with RequestConflict. Receipt and independent closure witnesses for the
guard are synthetic in this fixture; native revision, mutation, reopen, and
receipt behavior are real. No service, credentials or gateway were used.

Rust 1.89.0: `sh ci/check-ssdb-storage.sh PATH_TO_EXACT_SSDB_SOURCE --crash`
passed 21 tests (including four named upstream SIGKILL tests), zero failed
or ignored. Rust 1.85.0 `sh ci/check.sh`: format, Clippy, 37 tests and
release build passed. Enrolled client/service and isolation remain separate
live qualifications on srv22075 when approved Fleet access is available.

Published: `96ab357470de33631938cd1d3f4d9db70ed1e887`.
