# Build 4: native inline result expiry

Base `b77d381fd1ef4a23e9b78766246083e40acfe9c3`.

Both native inline observation surfaces apply the existing exclusive task deadline after checking current grant. Expired arithmetic output is withheld, while an authorized caller can still see the terminal state and event history until collection. An unrelated app is still denied. Snapshot bytes retain their unchanged expiration rules. No new external operation or live gate was tested.

- srv22075, Rust 1.85.0, `sh ci/check.sh` with locked offline dependencies and Git disabled: exit 0, formatting, strict Clippy, 76 tests across 12 suites, optimized release. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-inline-result-expiry`, logs `.build-tools/ci-dot-inline-result-expiry/{output,exit}`.
- The named regression `inline_result_expires_after_authorization_without_discarding_progress` passed. It returns `42` before expiry, delays a successful grant check across the actual deadline, then checks both output surfaces, the preserved authorized event history, and wrong-app denial.

- `src/tasks.rs`: exact blob `ac2fab1e522610b69b28ab0b006f12e6052a7f06`
- `tests/local_runtime.rs`: exact blob `9c023333c8cdf537edc93d603a7dbf20172d9906`
