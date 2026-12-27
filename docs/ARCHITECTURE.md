# Mini Horizon V2 — System Architecture Map

**Document status:** proposed target architecture with implemented local slices.
**Implementation status:** core runtime slices and the fail-closed AMF adapter boundary are implemented; external AMF/Auth/ANP/SSDB/ZERO integrations remain individually gated.
**Compatibility status:** the AMF adapter contract is documented; the canonical backend binding is not yet qualified.

## 1. Mission

Mini Horizon V2 is a reusable, capability-oriented runtime for multiple applications and devices. It owns shared infrastructure and capability lifecycle. Applications declare requirements and business logic; they do not each build their own scheduler, connector manager, session fabric, persistence engine or policy machinery.

The runtime must support local embedded use, a local sidecar/service, and a distributed/federated deployment without pretending those modes have equivalent trust or availability.

## 2. Logical architecture

```text
                         APPLICATIONS
       Terminal V4 | Sellxbuy | R2D2 | Future products
                              |
                     Application SDK / API
                              |
                    APPLICATION BOOTSTRAPPER
       manifest -> validate -> resolve -> provision -> bind
                              |
                    CAPABILITY CONTROL PLANE
       registry | versions | dependencies | grants | bindings
       lifecycle | health | placement | quotas | policy
                              |
                 SHARED CAPABILITY RUNTIME
       provider host | async task engine | event fabric
       resource manager | session manager | recovery manager
                              |
                    CAPABILITY PROVIDER PLANE
       Native Rust | Isolated process | Remote provider
       Built-in providers | MCP adapters | Device providers
                              |
                    INFRASTRUCTURE ADAPTERS
       Arcum Auth | ANP | SSDB GRID | ZERO | transports
```

Cross-cutting services: identity, tenant isolation, audit, observability, configuration, release provenance and policy evaluation. These are runtime services, not capabilities that applications can grant to themselves.

The system hierarchy is Zero Horizon -> Mini Horizon V2 -> amf_adapter -> canonical AMF. AMF remains an independent infrastructure product and SDK; its integration surface is a child component of the Mini Horizon V2 ecosystem, not a sibling application adapter. Zero Horizon consumes V2 capabilities through this runtime boundary.

## 3. Architectural planes

### A. Application plane
Contains application manifests, app identity, app-specific configuration, domain logic and UI/API. Apps request capability interfaces and receive scoped bindings. Apps cannot directly mutate the global registry or bypass policy.

### B. Bootstrap and composition plane
Validates application manifests, resolves capability versions and dependency graphs, checks policy and resource budgets, creates app-scoped bindings, starts providers when needed and reports readiness. It is declarative and repeatable; bootstrap must be idempotent.

### C. Capability control plane
Owns capability descriptors, provider registrations, versions, compatibility, dependency graph, lifecycle transitions, grants, leases, quotas, health and placement metadata. Registry visibility is not authorization. A capability being installed or enabled does not mean an application is permitted to use it.

### D. Execution plane
Runs asynchronous tasks and provider operations. Owns task IDs, queueing, worker selection, deadlines, cancellation, retries, idempotency, progress events and result references. It must not infer authority from a task ticket; each effect is checked at the execution boundary.

### E. Provider plane
Implements actual abilities behind stable contracts. Three provider classes:
- **Native provider:** reviewed Rust code in the trusted runtime build.
- **Isolated provider:** separate process/container with narrow IPC and explicit resource limits.
- **Remote provider:** remote service reached through authenticated, policy-controlled transport.

An adapter is not proof that the underlying service is qualified. Provider metadata must carry evidence and qualification state.

### F. Infrastructure plane
Adapters to independent Arcum systems include Arcum Auth, ANP, SSDB GRID, ZERO and transport. AMF is deliberately placed inside the Mini Horizon V2 ecosystem as amf_adapter, a WRAP over canonical mh-amf; it is not represented as an unrelated sibling adapter. Mini Horizon consumes canonical interfaces rather than forking authority, protocol or database implementations.

#### AMF ownership and trust boundary
- amf_adapter owns V2-facing capability projection, catalogue generation/digest fencing, invocation-shape validation and workflow proposal wrapping.
- The canonical authority remains mh-amf: its Guard authorization and revocation are delegated through CanonicalAmfPort; workflow planning is delegated through the same canonical boundary.
- The adapter does not implement a second Guard, issue grants, or interpret catalogue discovery as approval.
- Canonical invocation scope carries tenant, caller, service, operation, payload digest, expiry, nonce and policy revision. The V2 adapter also pins the complete catalogue digest and adapter generation.
- A catalogue generation change must advance the canonical policy revision as well. This is required because the upstream InvocationScope carries policy revision but does not itself carry the adapter catalogue generation.
- Workflow plans are proposals. Each step requires a fresh exact Guard decision and destination/effect-boundary approval; a plan or ticket is never execution authority.
- Projection into V2 Catalogues and BindingManager creates metadata-only provider registrations. Providers stay Registered, unhealthy and unqualified; no Binding is created and no operation is executable.
- The default adapter has no canonical backend and fails closed. A local test double proves the interface and denial semantics only; it is not a live AMF engine, SSDB, Auth or transport qualification.
- The production CanonicalAmfPort implementation must map to the pinned TEST11R/mini-horizon mh-amf::LaboratoryGuard::{authorize,revoke} and mh_amf::workflow::plan_workflow interfaces, backed by the canonical AMF Guard and service registry. See [AMF Adapter Contract](AMF-ADAPTER-CONTRACT.md).

## 4. Core subsystems

| Subsystem | Responsibility | Must not do |
|---|---|---|
| Identity & tenancy | Resolve human, app, service, device and workload principals | Turn membership into permission |
| Capability registry | Discover descriptors and provider versions | Grant use merely because listed |
| Dependency resolver | Solve version and dependency constraints | Start untrusted code while resolving |
| Lifecycle manager | Install/register, enable, drain, disable, upgrade, revoke | Destroy in-flight state without policy |
| Binding manager | Bind app + tenant + capability + provider + grant | Share credentials or app state |
| Policy/authority | Validate grants and effects at use time | Trust caller-supplied tenant IDs |
| Application-client catalogue | Register and resolve app identities, manifests, requested capabilities and app-scoped bindings | Treat an app client as a worker or let catalogue membership grant permission |
| Capability/provider catalogue | Resolve available capability contracts to compatible built-in, installed or remote providers | Treat registration, health or discoverability as authorization |
| Remote workforce adapter | Reconcile only Arcum Horizon-assigned remote workers and their workforce leases | Treat Mini Horizon's own host as a workforce entry or issue remote workforce leases |
| Native host execution provider | Execute eligible tasks on the Mini Horizon host under local reservations and policy | Require a Horizon workforce lease for native host execution |
| Scheduler | Async task lifecycle and task-specific execution leases | Confuse a Horizon workforce lease with a task lease or execute without destination authorization |
| Event fabric | Progress, completion, failure and subscription | Leak cross-tenant event payloads |
| Resource manager | CPU, memory, concurrency, storage and rate quotas | Permit unbounded provider allocation |
| Persistence adapter | Durable records, checkpoints and recovery | Claim durability without SSDB qualification |
| Network/session | Authenticated sessions and remote provider links | Treat lab transport as production ANP |
| Audit/observability | Append-only security-relevant events and metrics | Log bearer secrets or private payloads |
| Bootstrapper | Provision app dependencies and bindings | Mark app ready before required gates pass |
| AMF adapter | WRAP canonical Guard, descriptive service catalogue and proposal-only workflow planner | Create a duplicate grant authority, enable imported providers, or treat plans as permits |

## 5. Capability lifecycle state machine

A capability has separate registry, provider and consumer states.

Registry/provider lifecycle:

```text
DISCOVERED -> VALIDATED -> REGISTERED -> ENABLED -> HEALTHY
                                   |         |         |
                                   v         v         v
                                REJECTED  DISABLED  DEGRADED
                                              |
                                              v
                                           DRAINING -> DISABLED
                                              |
                                              v
                                           REVOKED
```

Qualification is an orthogonal evidence state, not a lifecycle shortcut:
`UNREVIEWED | INSPECTED | TESTED | QUALIFIED | PRODUCTION_APPROVED`.

Application binding lifecycle:
`REQUESTED -> RESOLVED -> AUTHORIZED -> BOUND -> READY`, with failure, expiry, revocation and unbind paths. A binding may become unavailable if its provider degrades or its grant expires.

## 6. Runtime request flow

1. App starts with an authenticated application identity.
2. Bootstrapper reads and validates the signed/versioned manifest.
3. Resolver selects provider versions and computes a dependency graph.
4. Policy engine evaluates app, tenant, environment and requested scopes.
5. Resource manager reserves bounded resources.
6. Lifecycle manager activates or reuses the provider.
7. Binding manager creates an app/tenant-scoped capability handle.
8. App submits an async operation through the SDK.
9. Execution boundary revalidates grant, provider health, quota, deadline and effect class.
10. Scheduler leases the task to an eligible worker/provider.
11. Provider emits progress and terminal result; events are tenant-scoped.
12. Result reference and audit record are persisted; resources and leases are released.

## 7. Native host execution and remote workforce

Mini Horizon's own host is the built-in, default execution target. It is not a worker instance in its own worker catalogue, is not registered as a remote workforce candidate, and does not need an Arcum Horizon workforce lease. The runtime accounts for its CPU, memory, storage, concurrency and installed capabilities through its native resource manager. A task may execute natively when its capability requirements, host capacity, health, app binding, grant, quota, effect policy and destination authorization all pass. Mini Horizon creates a local task reservation with generation/fencing for the attempt; this is not a workforce lease.

Remote workers are optional federated capacity. They are separate worker instances owned outside the Mini Horizon host and are eligible only when Arcum Horizon assigns the exact worker to the tenant and zone under a valid workforce lease. Mini Horizon's remote workforce catalogue is only a verified projection of those assignments; it does not include the native host or application clients.

**The two lease layers apply only to remote-worker scheduling:**

1. Horizon workforce lease: authorizes a remote worker's availability to a zone.
2. Mini Horizon task execution lease: reserves that remote worker for one task attempt.

Native host execution requires no Horizon workforce lease. It still requires all local identity, app-binding, capability, authorization, quota and resource checks. Remote fallback is allowed only where the app's placement policy, grant, data-residency, effect, cost and destination policies permit it. See [Workforce Integration](WORKFORCE-INTEGRATION.md) for the remote-workforce contract.

## 8. Deployment topologies

- **Embedded:** runtime hosted in an application process. Appropriate for development and tightly controlled local deployment. Does not imply process isolation.
- **Sidecar:** application communicates with a local authenticated runtime service. Preferred isolation boundary for independently managed providers on one host.
- **Federated:** multiple runtime nodes coordinate through authenticated ANP links and central policy/placement services. This mode is unavailable until ANP and multi-host qualification pass.

A deployment mode is a topology, not a security level. Production readiness is independently gated.

## 9. Trust boundaries

- Application to runtime SDK/API.
- Runtime control plane to provider host.
- Trusted native code to isolated provider process.
- Local host to remote node over ANP.
- Runtime to Auth/AMF/SSDB/ZERO adapters.
- Tenant A to tenant B.
- Control-plane metadata to execution authorization.

All boundaries need authenticated identity, explicit contract version, bounded input, timeout, cancellation behavior, audit and fail-closed error semantics.

## 10. Architectural decisions

1. Use capability descriptors and provider implementations as separate concepts.
2. Use stable, versioned contracts; never expose crate-internal Rust types as a cross-process ABI.
3. Keep one shared async execution service with per-tenant quotas and per-app task namespaces.
4. Use SSDB GRID through the canonical adapter once qualified; do not embed a second database.
5. Use AMF Guard for canonical effect authorization; do not invent a parallel grant authority.
6. Use Auth for canonical identity/token verification when its integration is authorized and available.
7. Use ANP for distributed runtime communication only after canonical transport qualification.
8. Use ZERO for execution isolation only after independent qualification.
9. MCP is an integration capability/provider family, not the whole capability system.
10. Dynamic native library loading is not a default extension mechanism. Third-party extensions start isolated.

## 11. Explicit non-goals

- Rewriting every original crate before establishing contracts.
- Copying the original repository and renaming it V2.
- Treating every crate as a capability.
- Equating discovery, registration, enablement, health, qualification and authorization.
- Opening remote execution because a socket or handshake works.
- Allowing apps to pass arbitrary authority claims or tenant identifiers.
- Claiming production readiness based on unit tests or a single-host lab.

## 12. Open design decisions before implementation

- Exact capability descriptor serialization and signature envelope.
- Whether registry metadata is stored directly in SSDB GRID or through a dedicated AMF service boundary.
- Native provider lifecycle and restart semantics.
- IPC protocol for isolated providers.
- Event delivery guarantees and retention.
- Task/result payload storage and maximum sizes.
- Multi-region consistency and control-plane outage behavior.
- Upgrade compatibility and rollback rules.

These decisions must be closed in design reviews and architecture decision records before implementation milestones depend on them.


## 13. Core-independent extensibility requirement

A compatible future component MUST be addable without editing or recompiling Mini Horizon core source. The core provides stable, versioned extension contracts; a package supplies a signed manifest, provider artifact, declared capabilities, dependencies, configuration schema, resource bounds and lifecycle protocol.

The supported extension path is:

`package -> verify -> validate -> resolve -> stage -> isolate -> authenticate -> health-check -> register -> approve/enable -> grant -> bind`.

Installation, registration, enablement, qualification and authorization remain separate states. Third-party code runs in an isolated provider class by default. Arbitrary native dynamic-library loading inside the trusted core is not an extension mechanism. Remote providers remain gated on authenticated ANP and multi-host qualification.

The complete normative requirements and acceptance tests are in [Extensibility Contract](EXTENSIBILITY-CONTRACT.md). This is a design requirement only; no extension installer or runtime loader is claimed to exist.


## 14. AMF adapter implementation status

The V2 wrapper source is src/amf_adapter.rs, exported from src/lib.rs. The local contract tests are in tests/amf_adapter.rs. They cover deterministic digest calculation, monotonically fenced catalogue and policy revisions, fail-closed behavior when Guard or effect authority is absent/denies, proof invalidation after a catalogue change, metadata-only registration into V2 catalogues, unqualified provider lifecycle, and proposal-only workflow planning with exact step authorization.

This implementation is an adapter boundary, not a completed production connection. No concrete CanonicalAmfPort is included in this V2 branch because the canonical mh-amf dependency graph currently has a separate Rust 1.88 toolchain and private pinned crates, while V2 remains pinned to its Rust 1.85 compatibility line. The deployment bridge must compile against the exact pinned upstream source in its supported host and delegate to it; until that bridge is present and verified, authorization and workflow planning return BackendUnavailable. No local fallback is permitted.
