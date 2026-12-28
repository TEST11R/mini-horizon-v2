# Mini Horizon Canonical AMF Runtime

This Rust 1.88+ package provides the concrete production-side implementation of the Mini Horizon V2 CanonicalAmfPort contract.

## Authority and data flow

Mini Horizon V2 AmfAdapter -> SsdbCanonicalAmfPort -> pinned mh-amf -> canonical AMF Guard / durable service registry / durable catalogue.

The port opens the canonical Guard, DurableServiceRegistry, and DurableCatalogue against one pre-enrolled tenant SSDB table. It does not create a database, table, grant, or local policy engine. Invocation and revocation delegate to the upstream LaboratoryGuard; workflow planning delegates to mh_amf::workflow::plan_workflow with a fresh canonical durable service snapshot.

load_catalogue_snapshot projects only canonical active service records and matching metadata records into the V2 snapshot format. Because the upstream stores per-service revisions rather than one global policy revision, this adapter deliberately requires all active service and metadata records in a tenant/router snapshot to share the same non-zero revision. A mismatch fails closed. The V2 generation remains a separate monotonic projection fence.

## Usage

1. Open SsdbCanonicalAmfPort with an enrolled connection file and an already provisioned SSDB table.
2. Wrap it in Arc and call build_adapter(max_catalogue_age_seconds).
3. Call refresh_catalogue with the trusted tenant/router scope and next adapter generation.
4. Supply the actual destination Shield/Zero AmfEffectBoundary to each invocation and proof revalidation call.

There is no default effect-boundary implementation in this crate. Omitting that authority causes V2 invocation to fail before consuming the canonical Guard nonce. Do not substitute the test fixture for a production effect boundary.

## Build

This package is deliberately isolated from the Mini Horizon V2 Rust 1.85 core toolchain. From this directory:

    cargo test --locked
    cargo clippy --locked --all-targets -- -D warnings

The canonical AMF crates are pinned to TEST11R/arcum-amf commit 5223344372bc49a2845615b3c590deb4b20a86d8. The small vendor/mh-amf wrapper source is copied from TEST11R/mini-horizon commit 8c6eac00625513edde083085932838b2d23b0104; see UPSTREAM.md.

## Qualification status

Local tests use the canonical Guard's MemoryKvStore fixture and canonical durable registry APIs. They verify delegation, replay, revocation, catalogue consistency, workflow planning, V2 adapter wiring, and fail-closed behaviour when the SSDB connection is missing. They do not prove access to a live tenant SSDB Rack, real Arcum Auth identity, destination Shield/Zero policy, ANP transport, Terminal V4 Gateway dispatch, or production execution. Those remain independent release gates.

The AMF pin above is the tested dependency-only Serde 1.0.230 follow-up to the original AMF revision a71d5aa57d01c752aba6074050e9cb1c13415643. See `docs/AMF-SERDE-230-QUALIFICATION.md` (repository root).
