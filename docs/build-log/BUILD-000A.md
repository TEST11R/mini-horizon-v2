# Build 0 follow-up: reproducible locked release outputs

Tested source: `6e7ef35caba1440de3ab7fe3a5fdda4111d4ea41`.

`sh ci/check-reproducible.sh` built the locked Rust 1.85.0 release from
two fresh source paths and separate target directories on Linux x86_64,
offline with the existing cache. Both pairs compared byte for byte:

- `libmini_horizon_v2.rlib`: `bc2f4337b16f9a28c4571fc9efe565fd4a07d027e69f73b598e48444af49cc7b`
- `examples/provider_peer_lab`: `81d32f8feeded5aa30748c7f6a48458acded88b7d345c5ba7de7c179f9722c05`

The paths were remapped, incremental compilation disabled and the source
date pinned. This establishes same-host repeatability with this toolchain,
not reproducibility across linker versions or hosts. The peer fixture was
compiled, not run. No package was signed, installed or deployed.
