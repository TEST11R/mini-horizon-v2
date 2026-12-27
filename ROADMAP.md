# Mini Horizon V2 Roadmap

All entries begin as **design work**. A milestone becomes implemented only after code exists and tests pass; it becomes qualified only after its stated evidence is reviewed. Documentation does not qualify a component.

| ID | Milestone | Exit evidence | State |
|---|---|---|---|
| V2-001 | Architecture and component map | Reviewed architecture, migration map, trust boundaries | Documentation baseline created |
| V2-002 | Contract and naming ADRs | Frozen descriptor, provider, binding and task contracts | Open |
| V2-002E | Extensibility contract freeze | Signed package model, isolated provider boundary, lifecycle, compatibility and no-core-rebuild acceptance plan | Design specification committed; review/freeze open |
| V2-002W | Workforce catalogue and Horizon lease contract | Native host reservations and a remote-only Horizon workforce projection; assignment reconciliation; separate workforce and task leases; source-aware scheduling and denial tests | Design specification committed; review/freeze open |
| V2-003 | Capability registry | CRUD, signatures, revisions, tenancy and stale-update tests | Open |
| V2-004 | Provider lifecycle | Start/health/drain/stop/upgrade/revoke state-machine tests | Open |
| V2-005 | Binding and grant model | App/tenant scoped bindings; AMF authorization; revocation tests | Open |
| V2-006 | Dependency resolver | Deterministic DAG, semver constraints, cycle/conflict tests | Open |
| V2-007 | Async execution core | Submit/observe/result/cancel, idempotency, deadlines and quotas | Open |
| V2-008 | Application manifest | Signed manifest validation and policy request handling | Open |
| V2-009 | Application bootstrapper | Idempotent resolve/provision/bind/readiness/rollback tests | Open |
| V2-010 | Persistence and recovery | SSDB-backed restart, crash, torn-write and replay evidence | Blocked on SSDB qualification |
| V2-011 | Isolated provider host | IPC, OS limits, process crash and tenant isolation tests | Open |
| V2-012 | Core adapter integration | Auth, AMF, SSDB, ANP and ZERO contract/integration evidence | Individually gated |
| V2-012A | AMF WRAP adapter boundary | Canonical mh-amf port, catalogue generation/digest pinning, proposal-only workflow planning, Guard + effect denial tests | V2 boundary/tests implemented; canonical backend binding and production qualification open |
| V2-013 | Terminal V4 pilot | Real app attaches and consumes approved capabilities | Open |
| V2-014 | Multi-host federation | Independent two-host qualification and adversarial tests | Blocked on ANP and host qualification |
| V2-015 | Release and operations | Signed install/update/rollback, observability and runbooks | Open |
| V2-016 | Multi-runtime Client App Template and generator | Shared app manifest and pre-auth config; Rust and Python generation; preserve stable app IDs; validate auth realms, tenant binding, secret references, cookies and generated projects | Rust/Python template and config-loader slice implemented; Python V2 transport and generic invocation remain open |
| V2-017 | Capability-gap acquisition | Authenticated proposal, deduplication, reviewed contract, provider build/qualification, signed registration, controlled enablement, app-scoped grants and consumer notification | Lifecycle specified; end-to-end implementation open |

## Recommended implementation order

1. Close V2-002, V2-002E and V2-002W contracts before committing to crate boundaries; V2-002E makes core-independent extension support mandatory and V2-002W freezes the Arcum Horizon workforce boundary.
2. Build a deterministic in-memory registry and fake provider.
3. Implement lifecycle, resolver and binding model with no external effects.
4. Implement async execution and per-tenant isolation.
5. Implement bootstrapper and a sample application manifest. Build and maintain the V2-owned multi-runtime Client App Template, stable app-ID preservation and pre-auth config contract as the common starting point for all apps.
6. Add AMF/Auth integration for real authority decisions.
7. Add SSDB durability only after canonical engine qualification.
8. Integrate the Arcum Horizon workforce adapter only against reviewed Auth/AMF/ANP contracts; keep native host execution independently usable and remote execution fail-closed until Horizon's H07 gate qualifies.
9. Add isolated provider host before third-party extensions.
10. Add ANP remote providers and ZERO-protected execution only after their independent gates pass.
11. Implement durable capability-gap proposal/review/acquisition (V2-017) after registry and qualification gates.
12. Integrate Terminal V4 as first pilot and validate the V2-owned template; then validate R2D2 and Sellxbuy as independent clients.

## Rules

- Do not port all 24 original crates wholesale.
- A compatible new component must be addable without editing or recompiling core source.
- Do not introduce a generic dynamic plugin loader before provider trust boundaries are designed; third-party providers are isolated by default.
- Do not let app-specific features leak into the runtime core.
- Do not claim production readiness from unit tests alone.
- Preserve original repo history and continue its qualification independently.
- Every milestone requires acceptance criteria, test evidence, known limitations and a checkpoint.
