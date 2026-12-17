# Build 0: reproduce the qualification-fence release

Two clean locked offline Rust 1.85.0 builds on srv22075 produced identical bytes for the library and provider lab example at the qualification-fence production source (`8e837e4`, unchanged in test-only `38e993e`). The example was compiled, not executed. These hashes do not apply to later production source.

| Artifact | Matching SHA256 in both paths |
| --- | --- |
| `libmini_horizon_v2.rlib` | `4c6fea8d5a4f96abb1e20daa3fda461db0a8a7a3a620bbf05a61d173ecf44526` |
| `examples/provider_peer_lab` | `3838c578ce0c7e2ba5829ad67a00993bc0178c60ed68c18f73ddb96eab9af8f8` |

Source stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-inflight-qualification-loss`, logs `.build-tools/ci-dot-qualification-core-reproducible/{output,exit}`. The pinned Terminal compatibility gate passed before `sh ci/check-reproducible.sh` and the build exited 0 with Git disabled. Source `src/bindings.rs` is the exact Git blob `a8b484b5c743c40335394e661bcca593c7ba7006`. This is release reproducibility, not package signing, an installed provider, or production qualification.
