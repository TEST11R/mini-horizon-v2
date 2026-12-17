# Build 3: trusted qualification withdrawal

Base `2d12299b039fee61af0c1e19484d520084b0c5c9`.

A trusted in-process runtime observation that withdraws qualification now disables the exact enabled provider generation and drains its older local reservations in the same call. Temporary unhealthiness with qualification retained does not fence the generation. A positive observation alone cannot enable a disabled provider.

srv22075 Rust 1.85.0 `sh ci/check.sh`, locked offline and Git disabled, exited 0: formatting, strict Clippy, 87 tests across 12 suites, and optimized release. The exact regression checks a held reservation, immediate local cleanup, rejection of stale completion and observation, and explicit fresh enable. No live provider process or remote operation was stopped. Test `trusted_qualification_loss_fences_and_cleans_up_in_one_observation`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-trusted-qualification-withdrawal`, logs `.build-tools/ci-dot-trusted-qualification-withdrawal/{output,exit}`. This is trusted embedding bookkeeping, not a substitute for verified qualification or authoritative external closure. The nearby reproducibility checkpoint is for the preceding production code.

Exact Git blobs:
- `src/bindings.rs`: `48775b13c8a76b22569637b3b1f12c2be5957796`
- `src/local_runtime.rs`: `661461eb93d97e6f7964a2f1ac8f6e71d1e3cd3b`
- `tests/local_runtime.rs`: `da771f2365661f9613feb4d4f4309f5673d3ea44`
