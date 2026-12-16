# Build 8: exact seeded byte result through pinned Terminal Workloads

The lab passes a typed Terminal v1 device scope into a trusted native
snapshot adapter. The adapter supplies inert seeded bytes, checks
the exact resource, then only the authenticated scoped app can read
the completed slice. The test rejected a neighboring device, got
no pre-completion bytes, matched the expected bytes and rejected
another poll after revocation.

On srv22075, Rust 1.89.0 and the checked three-file Terminal export
`a7563bd182940c294979f164f079b25e31c9add6` passed all five selected
contract tests (13 unrelated tests filtered), locked and offline
with Git stubbed to fail. Fixture rustfmt passed, exact blob
`7f8f31a7b27bdb3167fbdefd05cfbce8531db637`. Core at unchanged preceding `14e92dc` passed
67 VPS tests, strict Clippy and locked release.

The Workloads interface is the real pinned interface; seed data,
app identity and grant are lab-only. No path was read, deployment,
real Terminal File Manager access or remote operation occurred.
