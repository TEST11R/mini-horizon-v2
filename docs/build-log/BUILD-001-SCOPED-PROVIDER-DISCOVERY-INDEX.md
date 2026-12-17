# Build 1: scope provider discovery lookup

Base `1d2de51418f0d13469672f58b7137480d275dc05`.

Compatible provider discovery now looks up only the requested tenant and capability rather than walking unrelated registry records. Provider identity stays unique per tenant. A rejected duplicate or incompatible registration makes no index entry; ordering of accepted candidates is unchanged. Discovery still grants no access.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with locked offline dependencies and Git disabled: formatting, strict Clippy, 82 tests across 12 suites, and optimized release. The scoped index regression exercised two tenants and capabilities with the same provider ID. Test: `scoped_provider_index_excludes_rejected_aliases_and_preserves_order`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-scoped-provider-index`, logs `.build-tools/ci-dot-scoped-provider-index/{output,exit}`. No production service, credential, or provider process was exercised.

Exact Git blobs:
- `src/registry.rs`: `36bd72b2c5225f1ea3a370c11a2280b41d404ae9`
- `tests/registries.rs`: `2e3d36967fda645fb3f3bd7bb9256f5ca07dc060`
