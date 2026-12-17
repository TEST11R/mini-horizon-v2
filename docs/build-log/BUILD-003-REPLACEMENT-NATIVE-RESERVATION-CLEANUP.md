# Build 3: provider replacement releases older local reservations

Base `8a14d912b4b21da857b81f638c810af3851770f2`.

Successful replacement of a disabled provider now releases local native reservations associated with older generations of that same tenant/provider. The replacement receipt reports completed and pending local cleanup. A rejected replacement still leaves native reservations alone. This does not prove any external process or remote operation stopped.

srv22075 locked offline Rust 1.85.0 `sh ci/check.sh`, Git disabled, exited 0: format, strict Clippy, 84 tests across 12 suites, and optimized release. The extended replacement regression holds the only native slot before replacement, proves it is released, denies stale completion, then runs a freshly qualified task. Named test: `provider_metadata_and_generation_replace_together_only_when_disabled`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-provider-replacement-task-drain`, logs `.build-tools/ci-dot-provider-replacement-task-drain/{output,exit}`. Prior exact reproducibility checkpoint is a different production build.

Exact Git blobs:
- `src/tasks.rs`: `242bf6b96ff815986de8814e3451a978957e9fe4`
- `src/local_runtime.rs`: `c5b34bbaca638174e56e012b0643ddc23ec57f16`
- `tests/local_runtime.rs`: `bce3e722d887567fa42f7e4b2fb2ee696d75dd9c`
