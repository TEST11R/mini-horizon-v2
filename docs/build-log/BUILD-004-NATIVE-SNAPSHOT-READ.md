# Build 4: bounded scoped snapshot reads on the native host

The trusted embedding can submit a slice of immutable bytes that
it has already lawfully captured for an exact app resource.
Mini Horizon does not open a file, path, socket or worker in this
operation. The native path separately checks app identity, exact
resource grant, native capability/operation, memory budget,
admission, completion, and deadline. Slices are limited to 64 KiB;
queue-retained data stays under known host memory and a 4 MiB hard
cap. The app may fetch bytes only after completion, with a fresh
matching grant and an unexpired task.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed format, strict
Clippy, 67 tests across 12 suites, and locked offline release.
The integration regression covers invalid ranges, memory admission,
wrong resource/app, no pre-completion result, active reservation
accounting, exact idempotency, changed bytes conflict and denial
after revocation. A fixture typo was fixed before the successful
full gate. Only inert supplied bytes were used. No real Terminal
enrollment, filesystem provider, remote operation or deployment.

## Separately verified preceding core release

Rust 1.85.0 `sh ci/check-reproducible.sh` ran two independent
locked offline release builds on srv22075 for preceding `4564455`.
Both produced byte-for-byte matching files:

- Core library SHA-256 `14c340a95d945df1b1158026daf127834cf95701de32aead03ec0d0774bbd804`.
- Lab example SHA-256 `9540724ffc9d8ea89dd9db95ae00a9e58d883ee6cd53306121bb75ad29d838a8`.

Those hashes do not apply to the new byte-result implementation.
