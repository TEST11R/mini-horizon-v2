# Build 0: reproducible app lifecycle release

On srv22075, two clean source/target paths rebuilt the exact production
core of `7af59266ef49f2e6c94502ca9ab50de6c1e8e691` with Rust 1.85.0, locked offline and Git disabled.
Both pairs matched byte-for-byte. The source-identity check covered
`bootstrap.rs`, `local_runtime.rs` and `recovery.rs`. The tested example
was compiled, not executed.

- Library SHA256 `75b990bf4e7adf6b1c6fe3bca6f6dc2e7e2b273b9a3d70b25bb58fbe2b9647e2`
- Compiled example SHA256 `edbe48bc81a07b0e1e6ca2bde9529b82cc353b0205e0e6ef05830cfcb90e13c2`

Command: `sh ci/check-reproducible.sh`.
Evidence: `.build-tools/ci-dot-app-lifecycle-reproducible/{output,exit}`.

The preceding code checkpoint passed all 75 core tests, strict lint and
format checks, a locked release, and the two pinned Terminal evidence modes
on srv22075. These checks do not qualify live app enrollment, independent
persistent-worker closure, strict provider isolation, or an enrolled
SSDB service restore.
