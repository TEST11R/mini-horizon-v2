# Build 011 — AMF WRAP adapter boundary

**Date:** 2026-12-27
**Branch:** implementation/continuous-build
**Status:** PARTIAL / NOT RELEASE. The V2 WRAP boundary is implemented and locally tested. A concrete production canonical port and live AMF upstream are not installed.

## Scope and source recovery

Recovered and inspected the original Mini Horizon source contract from TEST11R/mini-horizon commit 8c6eac00625513edde083085932838b2d23b0104:
- crates/mh-amf/src/lib.rs
- crates/mh-amf/src/workflow.rs
- docs/M14-MULTI-MCP.md
- checkpoints/LATEST.md

The canonical AMF dependency is TEST11R/arcum-amf commit a71d5aa57d01c752aba6074050e9cb1c13415643. The original mh-amf package wraps amf-contracts, amf-core, amf-guard and amf-storage.

The builder prompt's authorize_invocation name was corrected after inspection: the actual mh-amf wrapper exposes LaboratoryGuard::authorize(scope, now_unix) and LaboratoryGuard::revoke(scope). Workflow planning is mh_amf::workflow::plan_workflow. The canonical invocation scope includes tenant, caller, service, operation, exact payload SHA-256 digest, expiry, 16-byte nonce and policy revision. The inspected workflow executor remains closed and returns ExecutionRefusal::Closed.

## Implementation

- Added src/amf_adapter.rs and exported it from src/lib.rs.
- Added the injected CanonicalAmfPort seam. There is no default backend; absent backend returns BackendUnavailable. No local Guard/grant store or duplicate planner is created.
- Added tenant/router-scoped, bounded AMF catalogue snapshots, deterministic full catalogue SHA-256 pins, adapter generation fencing and canonical policy-revision monotonicity. Same generation with changed content is rejected; a new generation without an increased canonical policy revision is rejected.
- Added atomic preflight for V2 capability/provider catalogue projection: duplicate IDs, incompatible contracts, references, per-tenant/global limits and provider-per-capability limits are checked before mutation.
- Projection adds descriptive capability/provider metadata only. Providers remain unqualified/disabled and no application binding or authorization is created.
- Invocation requires both the canonical Guard port and the existing destination/effect boundary. Missing or denying authority fails closed. The opaque proof pins the exact catalogue. Revalidation rechecks pin freshness and destination effect; the final dispatcher must still perform immediate authorization before any effect.
- Workflow planning delegates to canonical mh-amf and returns a private proposal. The adapter validates definition bounds, IDs, dependency graph shape, result identity, exact step set, topological order and approval set. Each step requires a separate fresh exact Guard/effect decision. No workflow execute API is exposed.
- Updated README, architecture, migration map, roadmap, client template and next-builder handoff.

## Tests

Focused: cargo test --offline --test amf_adapter — 9 passed, 0 failed, 0 ignored.

Full: cargo test --offline --all-targets — 115 passed, 0 failed, 0 ignored across 17 test groups.

Formatting: cargo fmt --all -- --check — pass.

Lint: cargo clippy --offline --all-targets -- -D warnings — pass.

These were run on the local checkout on era. They use a fake CanonicalAmfPort for boundary tests. They do not qualify the real AMF Guard, SSDB persistence, Auth, ANP, provider isolation, Terminal V4 dispatch or Zero-native execution.

## Remaining release gates

1. Implement a concrete CanonicalAmfPort against the exact pinned mh-amf source on a compatible, reviewed production toolchain. Map canonical Denial values without converting errors into allows.
2. Obtain the service catalogue and canonical policy revision from the same AMF authority and prove atomic advancement with every descriptor/policy change.
3. Qualify the real SSDB-backed Guard for unavailable storage, restart, replay, revocation and stale grants.
4. Integrate canonical Arcum Auth identity and destination Shield/Zero effect authority.
5. Inject a separately qualified V2 provider into Zero Horizon and Terminal V4; prove current Ship/member scoping, connector grant, AI Master approval, Guard denial, revocation, replay, stale catalogue and final revalidation.
6. Qualify ANP only for remote/federated use; keep all unqualified paths unavailable.

No production AMF claim is made by this build log.
