# Build 3: fence an enabled provider generation after qualification loss

Base `c794f5d48a902bc1ee80d21d508a1728a9994977`.

Temporary unhealthiness can recover within a provider generation while qualification remains valid. Once an enabled generation loses qualification, a later positive observation cannot revive it. A trusted disable and fresh qualified enable advance the generation, so handles from before the loss stay fenced.

srv22075 Rust 1.85.0 `sh ci/check.sh`, locked offline with Git disabled, exited 0: formatting, strict Clippy, 86 tests across 12 suites, and optimized release. The regression covers temporary unhealthy recovery separately from qualification loss. No actual provider process or live qualification was tested. Test `lost_provider_qualification_requires_a_new_enabled_generation`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-provider-qualification-fence`; logs `.build-tools/ci-dot-provider-qualification-fence/{output,exit}`. Existing operation-grant checks and privileged provider transition boundary are unchanged.

Exact Git blobs:
- `src/bindings.rs`: `a8b484b5c743c40335394e661bcca593c7ba7006`
- `tests/local_runtime.rs`: `6d31c2c44c93bf1cb09c3ab1aebb5d2f24798034`
