# Build 2: provider plan remains tenant scoped

Base `a620de61959a110176b67563f0702847ce664f3d`. Exact test-only change: `tests/bootstrap.rs`, Git blob `fabc9d3b56e33effcb011092b59b8a3d8461b755`, SHA256 `b5567af0ba48c22827ff011f08ecdcdb0c4e02871361fb16a4fa1c4748a01cc4`.

The same app manifest registered in two independently verified fixture tenants resolves against each tenant's own compatible providers. A newer provider in the second tenant is not chosen by the first tenant. Both plans still need a separate binding, and an invalid proof does not reveal the plan.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with locked offline dependencies and Git disabled: formatting, strict Clippy, 83 tests across 12 suites, and optimized release. This is a catalogue integration regression, not production auth or remote capacity. Test `app_deployment_plans_only_with_its_tenants_provider_candidates`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-tenant-provider-plan`, logs `.build-tools/ci-dot-tenant-provider-plan/{output,exit}`. Production source unchanged.
