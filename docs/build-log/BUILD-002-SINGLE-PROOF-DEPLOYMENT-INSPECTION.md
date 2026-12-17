# Build 2: inspect the exact app deployment with one proof

Base `8c9eeb921bb2f30ba8fa0371c3e4c472ca74b7dc`.

`LocalRuntime::inspect_client_deployment` returns the authenticated app's exact catalogue registration and compatibility plan under one proof, without establishing an operation-granted client session. The plan does not assert readiness or authorize access. Other apps cannot inspect that deployment using their own proof.

- srv22075: locked/offline Rust 1.85.0 `sh ci/check.sh`, Git disabled, exited 0: formatting, strict Clippy, 78 tests across 12 suites and optimized release. The regression `deployment_inspection_reads_one_proof_and_never_consults_operation_authority` verifies one proof, correct exact registration, no operation lookup and wrong-app denial. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-deployment-inspection`, logs `.build-tools/ci-dot-deployment-inspection/{output,exit}`.
- srv22075: pinned Rust 1.89.0 Terminal runner `sh ci/check-terminal-read-evidence.sh <pinned-terminal-source> --all-modes` passed both modes with 21 exact source files verified and two selected signed-read cases per mode. The lab reads app identity and compatibility before independently binding the exact resource. No live enrollment, Ship grant, or persistent worker closure was tested. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-deployment-inspection-terminal`, logs `.build-tools/ci-dot-deployment-inspection-terminal/{output,exit}`.

Exact Git blobs:
- `src/bootstrap.rs`: `c08cb3aef799204fefb5d03f3bd2f43a55a5c634`
- `src/local_runtime.rs`: `44c0d67077220e97f8fd13aa918122bc3add3cdf`
- `tests/local_runtime.rs`: `90d41b48daad39ec2d5c1e769d373a9e312d3bd1`
- `ci/fixtures/terminal_verified_capture.rs`: `c6f253378d84fdb4eaad9ee64be30467ea0f31da`
