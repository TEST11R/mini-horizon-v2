# Build 6: a revoked witness read is not an empty result

The witness-aware planner and queued-fence confirmation require an explicit
authenticated observation result. A denied, timed-out, or otherwise
unavailable read cannot produce a proposal or confirmation. Verified
empty and separately scoped positive witness sets retain their existing
behavior. Legacy callers not using a witness source are unchanged.

The native encrypted-file SSDB case revokes the signed ordered-stream
reader, sees the actual typed permission denial, and checks both V2
failure paths. It retains the stale-write conflict, prior signed
launch-intent, and positive exact-read assertions. No service or live
identity is used. Three selected Rust 1.89.0 offline tests passed on
disposable Dot Cloud, using 190 pinned SSDB files. Evidence:
`v2-resume/0106-witness-access-unavailable/{output,exit}`.

The exact VPS core checks and both Terminal portable modes run on
srv22075, using Rust 1.85.0 for core and Rust 1.89.0 for Terminal,
locked offline with Git disabled. Evidence:
`.build-tools/ci-dot-recovery-witness-read/{output,exit}`.
