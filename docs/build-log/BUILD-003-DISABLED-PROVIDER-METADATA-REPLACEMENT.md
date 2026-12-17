# Build 3: disabled provider metadata and generation replacement

Base `47a48a9537240a9fdbb4d854bc3489c8216dca00`.

Trusted in-process replacement now updates compatible provider metadata and its disabled installation generation together. A stale generation, incompatible descriptor, or enabled installation leaves old metadata unchanged. The replacement starts registered but unqualified. Only after fresh health/qualification observations and explicit enable can new scoped handles run; old handles remain fenced.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with locked offline dependencies and Git disabled: formatting, strict Clippy, 84 tests across 12 suites, and optimized release. The new regression drives an ordinary scoped native task through the freshly qualified fixture replacement rather than inspecting a private binding. Test: `provider_metadata_and_generation_replace_together_only_when_disabled`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-atomic-disabled-provider-replacement-v2`, logs `.build-tools/ci-dot-atomic-disabled-provider-replacement-v2/{output,exit}`. This is an in-memory trusted embedding operation, not signed package installation, actual qualification, or a live replacement. The initial test attempted private scope inspection; the production change was unchanged and the verified test uses public APIs only.

Exact Git blobs:
- `src/registry.rs`: `9ec7dab616bcabff373fe5243cec9ad4937688b8`
- `src/local_runtime.rs`: `34526fc8a70732ac8329a81174258f8b9d8715f8`
- `tests/local_runtime.rs`: `61ad5a4ac66eef41fd237e8ed8b27a38e735356e`
