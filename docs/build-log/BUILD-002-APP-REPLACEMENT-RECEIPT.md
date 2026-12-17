# Build 2: exact application replacement receipt

The scoped catalogue replacement returns the exact newly admitted app,
manifest version and fingerprint, and local deployment revision without
submitting single-use evidence a second time. The native runtime returns
the same receipt alongside cleanup of the old deployment. Existing
revision-only calls still delegate to this path. The receipt is metadata,
not an OAuth grant, provider readiness, or a new trust protocol.

The regression cases replace a same-version manifest with different
operations, check the exact new receipt and refuse stale overwrite, and
verify native tasks and old idempotency state are not inherited. Tests
use local fixture app identities only; no real enrollment or worker is
activated.

Primary VPS acceptance runs `sh ci/check.sh` (Rust 1.85.0) and the pinned
offline Terminal `--all-modes` runner (Rust 1.89.0), Git disabled. Evidence:
`.build-tools/ci-dot-app-replacement-receipt/{output,exit}`.


## Separate earlier core reproducibility

`sh ci/check-reproducible.sh` on srv22075 rebuilt exact recovery code in
`e0400b14762927c8528b86d7799d5e8e24ad64e0` twice from clean source and
target paths with Rust 1.85.0, locked offline and Git disabled. Both
output pairs matched byte-for-byte:

- Library SHA256 `beb41fadbde0dced8711e5579fe64dd6825f028768735811daa8079447ee9de2`
- Compiled example SHA256 `cf14c49f23963a4149a88141f3701008f8cfeb8583313b11cb9062a0eec7c5a7`

The example was not executed. These checks do not cover the newer
replacement receipt core. Evidence:
`.build-tools/ci-dot-witness-read-reproducible/{output,exit}`.
