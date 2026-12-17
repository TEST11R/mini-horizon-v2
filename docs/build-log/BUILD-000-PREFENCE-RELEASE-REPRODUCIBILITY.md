# Build 0: reproduce the release at the witness-aware recovery checkpoint

On srv22075, two clean source/build paths produced byte-for-byte equal locked offline Rust 1.85.0 release artifacts from `aa965d179448f19c8ea34bcabda00c0e7c4163ef`. `sh ci/check-reproducible.sh` exited 0; the compiled example was not executed. This establishes reproducibility of these exact bytes, not a signed bundle or a qualified provider run.

| Artifact | SHA256 in both builds |
| --- | --- |
| `libmini_horizon_v2.rlib` | `5732c5046fd10105923c98440a069879a2849f05094fd737c7c9c141f64ad167` |
| `examples/provider_peer_lab` | `ee246ab5e7fe1cbff5bce59f416e0e20a29763faa405186e1c9890b38792868a` |

Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-witness-before-queue-fence`, logs `.build-tools/ci-dot-prefence-reproducible/{output,exit}`. The relative paths are different in the two builds, and the build script compares actual output bytes. The exact inputs had already passed the 77-test VPS check. Git, network and CI were not used for either build. No install, credential or service changes were made.
