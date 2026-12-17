# Build 3: in-flight native work after qualification loss

Base `8e837e4b3ff23b3416e5515dc64d341d8636f153`. Test-only exact change `tests/local_runtime.rs`, Git blob `9a5f0c095ff3f13b0c1c525894d81b67cdf21c76`, SHA256 `16c248998bc1f9d413bff83aa2e99cc23b563a5c5070641c44731498a167a76a`.

The fixture now holds an actual native reservation when the provider loses qualification. Its completion is denied before any result is returned. Trusted disable releases the slot; after fresh qualification and enable, the earlier attempt is stale and still cannot complete.

srv22075 Rust 1.85.0 `sh ci/check.sh`, locked offline and Git disabled, exited 0: formatting, strict Clippy, 86 tests across 12 suites, and optimized release. This is native in-process custody, not external process shutdown or signed provider qualification. Extended test `lost_provider_qualification_requires_a_new_enabled_generation`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-inflight-qualification-loss`, logs `.build-tools/ci-dot-inflight-qualification-loss/{output,exit}`. No production source changes.

## Pinned Terminal compatibility

Both pinned Terminal signed-read modes still passed with the new qualification fencing. srv22075 used Rust 1.89.0 locked offline with Git disabled, verified 21 source files, and passed two selected tests in each mode with exit 0. This was lab compatibility, not live enrollment or provider qualification. Exact source `src/bindings.rs` a8b484b5c743c40335394e661bcca593c7ba7006. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-inflight-qualification-loss`; logs `.build-tools/ci-dot-qualification-fence-terminal/{output,exit}`. Command `sh ci/check-terminal-read-evidence.sh <pinned-terminal-source> --all-modes`, unchanged Terminal fixture.
