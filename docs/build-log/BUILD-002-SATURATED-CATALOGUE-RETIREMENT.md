# Build 2: retained identity fences at catalogue saturation

Base `906e50e31a8146b2aaafb25f47bdce1baef52138`. Exact test-only change: `tests/bootstrap.rs`, Git blob `b2a8271f88be5ab49871b088830a3b053716549c`, SHA256 `7b2d46a922d7de00152075c764475dfe605c425ac14d6902cb9dae3b22aebbca`.

At a saturated tenant's App Catalogue, an unverified request still fails authentication, an overflow registration does not create a readable identity, and retiring an app does not permit resetting its revision or consume another slot. An exact replacement transitions from the retired fence to its next active revision. Another tenant can independently enroll the same app identifier and retains its own revision.

On srv22075, Rust 1.85.0 `sh ci/check.sh` with locked offline dependencies and Git disabled exited 0: formatting, strict Clippy, 81 tests across 12 suites, and optimized release. The added public bootstrap regression uses fixture identity evidence only; no real product enrollment or operation grant was tested. Selected test: `saturated_tenant_keeps_retirement_fences_and_admits_replacements`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-saturated-catalogue-retirement`, logs `.build-tools/ci-dot-saturated-catalogue-retirement/{output,exit}`. No production source changed.
