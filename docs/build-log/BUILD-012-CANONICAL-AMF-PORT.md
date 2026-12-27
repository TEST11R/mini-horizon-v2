# Build 012 — Concrete canonical AMF port

**Date:** 2026-12-27  
**Owner:** Mini Horizon V2  
**Status:** Concrete source adapter implemented and locally tested; live production SSDB, destination effect, Auth and Gateway wiring remain open.

## Pinned source

- Mini Horizon wrapper: TEST11R/mini-horizon commit 8c6eac00625513edde083085932838b2d23b0104.
- Canonical AMF: TEST11R/arcum-amf commit a71d5aa57d01c752aba6074050e9cb1c13415643.
- Rust toolchain: 1.88.0, isolated from the V2 core's Rust 1.85 toolchain.

The small vendor/mh-amf package contains the unmodified upstream src/lib.rs and src/workflow.rs. Its manifest is isolated from the unrelated Mini Horizon workspace so the actual wrapper can be built against the exact canonical crates.

## Implementation

Added canonical-runtime/src/lib.rs with SsdbCanonicalAmfPort:
- opens LaboratoryGuard, DurableServiceRegistry and DurableCatalogue against one pre-enrolled SSDB table;
- delegates authorize and revoke to the pinned mh-amf LaboratoryGuard;
- delegates workflow planning to mh_amf::workflow::plan_workflow with a fresh canonical durable service registry snapshot;
- reads canonical durable service records and matching metadata records into the V2 AmfCatalogueSnapshot;
- requires matching service/metadata revisions and one shared non-zero revision across the active tenant/router snapshot; inconsistent revisions fail closed;
- exposes build_adapter and refresh_catalogue to wire the concrete port into the V2 AmfAdapter;
- provides no destination effect allow-policy. The host must inject the actual Shield/Zero AmfEffectBoundary.

The ordinary AmfAdapter::without_backend path remains fail-closed. No local Guard, grant table or workflow planner was added.

## Verification

- Canonical AMF workspace: cargo fmt --all -- --check passed; cargo test --offline --workspace passed 356 tests; cargo clippy --offline --workspace --all-targets -- -D warnings passed.
- Pinned mh-amf wrapper isolated against canonical local crates: 5 tests passed.
- Canonical runtime: cargo +1.88.0 fmt --all -- --check passed; cargo +1.88.0 test --offline passed 6 tests; cargo +1.88.0 clippy --offline --all-targets -- -D warnings passed.
- V2 core: 115 tests passed, formatting and strict Clippy passed.
- Terminal V4 arcum-control: 77 tests passed, formatting passed. Strict Clippy remains blocked by unrelated pre-existing lints in libssdb, arcum-domain and arcum-store.

Runtime crate tests use canonical MemoryKvStore fixtures. The production constructor's missing-connection test proves fail-closed initialization only; no live SSDB Rack/table was opened.

## Remaining acceptance gates

1. Qualify the real SSDB Rack connection and table schema; exercise restart, outage, revocation, replay and consistent service/catalogue revisions.
2. Enforce one canonical policy revision across all active tenant/router service records on every metadata/effect change.
3. Inject real Arcum Auth identity and destination Shield/Zero effect authority.
4. Connect the runtime to Zero Horizon and the Terminal V4 Gateway through a trusted transport/provider; prove Ship/member scoping and dispatch-time revalidation.
5. Qualify ANP, protected execution, provider isolation and end-to-end deployment separately.

This build is not a production release and does not claim live dispatch.
