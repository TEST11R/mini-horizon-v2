# Build 2: authenticated app catalogue registration view

Read only the calling application's current catalogue identity,
publisher, manifest version and deployment revision. Every read goes
through the existing verifier and active exact manifest check. This is
not readiness, operation authorization, or a cross-app list.

Rust 1.85.0 `sh ci/check.sh` exited 0 on srv22075: formatting, strict
Clippy, 63 tests across 12 suites and locked offline release. The new
integration test checks neighbor denial, revision change on deployment
replacement, disappearance on retirement and refusal to grant an
operation while the registration remains visible. No live Terminal
product registration or SSDB/provider run.

## Separate preceding core reproducibility

The VPS two-directory locked offline Rust 1.85.0 build of preceding
`4703e60` matched byte-for-byte and exited zero:

- Rlib SHA-256: `1a975f99e78fd8622a1907ed94c6f75766958cf7655be85eb48f6603f174c365`
- Lab example SHA-256: `e824bbc072aeb802e7d23e19fbb6f319ecb2cb750ec9a36e2c73b262c9f51552`

These hashes apply to the preceding restored-epoch core, not this new
catalogue view.
