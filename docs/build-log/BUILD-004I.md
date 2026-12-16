# Build 4 follow-up: driver reclaims native capacity after revocation

Parent: `bdc2f1ff73ca09ac1215842d52ce3c09607860d6`.

Revocation blocks an in-flight native attempt from publishing a result.
The driver can abandon the exact opaque attempt and releases that native
slot once without using the revoked application credential. It returns no
app data or authority and cannot clean up a different runtime's task. The
cancelled attempt remains fenced after authority is restored. This is
native bookkeeping, not proof of an external process or effect stopping.

Rust 1.85.0 `sh -x ci/check.sh`: formatting, Clippy, 40 tests (zero failed
or ignored) and release all passed. The assembly regression revokes access
after start, verifies finish denied, reclaims capacity, rejects duplicate
abandon and late result, then completes newly authorized work. No server
or isolated provider was launched.

Published: `d9e91174b3101834e78aefd04a022e27dd1baa1f`.
