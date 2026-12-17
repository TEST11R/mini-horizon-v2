# Build 2: authenticated app retirement returns a historical receipt

The existing catalogue retirement fence now returns exact scoped app
metadata, the retired manifest and generation, and the new fence from
the same authenticated proof. The native runtime pairs this with cleanup
of only the affected deployment. The legacy revision-only APIs keep
their behavior. Historical retirement is not registration, execution
authority, cancellation of an outside effect, or an independent closure.

The regressions use one-use evidence, deny active access after
retirement, and require a newly authenticated replacement against the
new fence. Another app progresses after the retired app relinquishes
its native reservation. Both focused tests passed in the offline
disposable Cloud check on the exact staged files.

Primary acceptance uses `sh ci/check.sh` (Rust 1.85.0) and both pinned
Terminal modes (Rust 1.89.0) on srv22075, locked offline and Git disabled.
Evidence: `.build-tools/ci-dot-app-retirement-receipt/{output,exit}`.
