# Build 6G: canonical SSDB service builds and an enrolled-client smoke fixture

Parent: `316ad5cf571282c864965c27e1f5f7e25797e36f`.

Verified 190 inputs of the exact canonical SSDB GRID source at
`8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`, including the untouched upstream
Cargo.lock. `ci/check-ssdb-service.sh` copies only the verified blobs into a
disposable workspace. Rust 1.89 built the actual `ssdb-desk` and
`ssdb-guardian` binaries offline and locked. The two selected upstream
frame/proof parity and typed decoder tests both passed; two socket-dependent
tests were not selected by this build check. The V2 service smoke compiled.
V2's Rust 1.85 local formatting, Clippy, 34 tests and release also passed.

The opt-in smoke would provision two disposable canonical application scopes,
test an actual enrolled client update/read and stale-version denial, check
the other scope cannot see the row, and restore after stopping the service.
It uses no existing data or secrets. On the managed cloud host the exact
smoke exited 101 before the fixture could open the private socket:
`Operation not permitted (os error 1)`. The separate upstream two-app flow
also failed waiting for a socket. Neither is a live pass. An attempted copy
of the sample binary to the gateway's V2 folder was explicitly refused by
SentinelX `path_not_allowed` (no writable file-operation paths). No sample
binary was transferred, no service on the gateway was started, and there was
no alternate transfer around that policy. On an authorized disposable host
that permits private Unix listeners, run the same script with `--live`.

Published: `807414c8a83f5b4913407600fbdc3e673b322b30`.
