# Build 0: reproduce provider replacement release bytes

Two clean locked offline Rust 1.85.0 builds on srv22075 produced byte-for-byte identical release library and provider lab example at the exact provider-replacement source (`58640d9` and the test-only `d472eef` successor). The script exited 0 with Git disabled; the example was compiled, not run. This is not a signed package or service qualification.

| Artifact | SHA256 in both clean paths |
| --- | --- |
| `libmini_horizon_v2.rlib` | `f40841e6a720a41b64b114550f379ebb0c5fe3f848d4a100e14c76521f3239d4` |
| `examples/provider_peer_lab` | `b282b30f3523fb6a279c04bd09159ce3a757dfdf48e45b09d5d05ab735388ca6` |

Source stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-compatible-provider-rollback`; verify logs `.build-tools/ci-dot-provider-replacement-reproducible/{output,exit}`. Ran `sh ci/check-reproducible.sh` after the 84-test VPS gate passed. Current provider metadata source blob `9ec7dab616bcabff373fe5243cec9ad4937688b8` and runtime blob `34526fc8a70732ac8329a81174258f8b9d8715f8`. The hashes apply only to this source, not any subsequent task cleanup change.
