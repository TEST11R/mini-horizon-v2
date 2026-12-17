# Build 3: compatible metadata rollback retains provider fencing

Base `58640d985296d2011fe0182c94fe559b82c8c39f`. Exact test-only change `tests/local_runtime.rs`, Git blob `f7d198adcfa71038265212f85f8f70561b0a9e88`, SHA256 `4382d4951cc3124e0b37a08c3f9fa0c781583d73c5517a126b63de28fcc99250`.

Restoring an older compatible provider descriptor still advances the catalogue revision and installation generation. A stale catalogue write cannot begin replacement. Fresh qualification is mandatory, and pre-rollback handles remain invalid even after the compatible version is restored.

srv22075 Rust 1.85.0 `sh ci/check.sh` with locked offline dependencies and Git disabled exited 0: formatting, strict Clippy, 84 tests across 12 suites, and optimized release. This verifies an in-memory metadata rollback, not a signed package rollback, executable swap, or live service. Extended test: `provider_metadata_and_generation_replace_together_only_when_disabled`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-compatible-provider-rollback`, logs `.build-tools/ci-dot-compatible-provider-rollback/{output,exit}`. Production source unchanged from the base.
