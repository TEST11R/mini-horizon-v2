# Build 6D: type-check and test recovery semantics with the canonical client

Parent: `d94210ae8304ac21a9d39691bdad8d55f7b5d457`.

The optional standalone fixture compiles a version-conditional update against
the actual pinned `libssdb::client::Session` API. It rejects the wrong restored
epoch or an all-zero mutation ID before encoding; changing the expected row
version changes the canonical frame. Committed generation is distinct from
row version. Protocol/exchange ambiguity cannot become success or a retry
decision. The wrapper is type-checked but its live mutation is never called.
No credential or SSDB socket is needed.

`sh ci/check-ssdb-client.sh PATH_TO_EXACT_LIBSSDB` passed on Rust 1.89.0:
12 tests (10 canonical, two V2 contract fixtures), zero failed/ignored.
V2 Rust 1.85.0 `sh ci/check.sh`: formatting, Clippy, 33 tests (zero
failed/ignored), and release passed. No native engine persistence, restore or
deployment was qualified.

Independent host evidence: a temporary Unix socket and separate non-root
child credential check passed on the dedicated test folder's data drive on
srv-23447. A package-only, checksum-verified Bubblewrap 0.11.1 probe on the
same host exited 1 before its static fixture ran:
`loopback: Failed RTM_NEWADDR: Operation not permitted`. Script, package
and socket scratch were removed; no system package or live service changed.
The successful socket smoke does not qualify isolation or unblock launch.

Published: `604a0a379ef50f401196d78bbcde730ceb2e9544`.
