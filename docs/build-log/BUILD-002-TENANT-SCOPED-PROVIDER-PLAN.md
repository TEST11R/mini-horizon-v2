# Build 2: provider plan remains tenant scoped

Base `a620de61959a110176b67563f0702847ce664f3d`. Exact test-only change: `tests/bootstrap.rs`, Git blob `fabc9d3b56e33effcb011092b59b8a3d8461b755`, SHA256 `b5567af0ba48c22827ff011f08ecdcdb0c4e02871361fb16a4fa1c4748a01cc4`.

The same app manifest registered in two independently verified fixture tenants resolves against each tenant's own compatible providers. A newer provider in the second tenant is not chosen by the first tenant. Both plans still need a separate binding, and an invalid proof does not reveal the plan.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with locked offline dependencies and Git disabled: formatting, strict Clippy, 83 tests across 12 suites, and optimized release. This is a catalogue integration regression, not production auth or remote capacity. Test `app_deployment_plans_only_with_its_tenants_provider_candidates`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-tenant-provider-plan`, logs `.build-tools/ci-dot-tenant-provider-plan/{output,exit}`. Production source unchanged.

## Pinned Terminal compatibility

After the provider index change, both pinned Terminal signed-read fixture modes passed on srv22075: Rust 1.89.0, locked/offline and Git disabled, 21 source files verified, two selected tests in each mode, true exit 0. No production auth, provider activation, or deployment was tested. Exact scope index `src/registry.rs` blob `36bd72b2c5225f1ea3a370c11a2280b41d404ae9`, using the unchanged Terminal fixture and stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-tenant-provider-plan`. Command `sh ci/check-terminal-read-evidence.sh <pinned-terminal-source> --all-modes`; logs `.build-tools/ci-dot-tenant-provider-terminal/{output,exit}`.
