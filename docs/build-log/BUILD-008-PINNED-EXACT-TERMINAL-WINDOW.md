# Build 8: a pinned Terminal read preserves the exact file identity

The exact V2 capture contract now runs through the real pinned
Terminal v1 Workloads trait in the disposable lab. The host owns
the fixture window and its verified file identity. An otherwise
identical request expecting another file identity is rejected.
The current scoped request receives the expected four bytes at
the declared offset. Preview and exact capture modes are separate,
and the same-member, revocation, replay, and app retirement checks
still pass.

`sh ci/check-terminal-v4-client.sh "$tools/ci-dot-008b/pinned-terminal" --source-export --all-tests`:
Rust 1.89.0 on srv22075, locked offline and Git stubbed, exact pinned
Terminal `a7563bd182940c294979f164f079b25e31c9add6`: all 18 passed,
none filtered, exit 0. Fixture `ci/fixtures/terminal_v4_client.rs` blob `b4dfc16335993e9818b91e864ef30bc3057b656c`,
SHA-256 `5a726e6a867224b4bc897ff4b9b1492832a0179ddf34ef9ae565a17521774215`;
format passed. Exact V2 core `824ec43415dda9f7ecb54bef2dbfde120a98ff25` passed 69 VPS tests,
fmt, strict lint and locked release.

Actual product still needs a prior authorized FileStat and the
verified signed connector's exact result at the same current app,
device and member scope. No file path, actual user data, terminal
selector, listener, or production deployment was used.
