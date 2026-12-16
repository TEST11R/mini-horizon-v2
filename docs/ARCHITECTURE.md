# Mini Horizon V2 — System Architecture Map

**Document status:** proposed target architecture.  
**Implementation status:** not implemented.  
**Compatibility status:** contracts to be specified and reviewed before code.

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
       Arcum Auth | AMF | ANP | SSDB GRID | ZERO | transports
```

Cross-cutting services: identity, tenant isolation, audit, observability, configuration, release provenance and policy evaluation. These are runtime services, not capabilities that applications can grant to themselves.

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
Adapters to independent Arcum systems: Auth, AMF, ANP, SSDB GRID, ZERO and transport. Mini Horizon should consume their canonical interfaces rather than fork their authority, protocol or database implementations.

## 4. Core subsystems

| Subsystem | Responsibility | Must not do |
|---|---|---|
| Identity & tenancy | Resolve human, app, service, device and workload principals | Turn membership into permission |
| Capability registry | Discover descriptors and provider versions | Grant use merely because listed |
| Dependency resolver | Solve version and dependency constraints | Start untrusted code while resolving |
| Lifecycle manager | Install/register, enable, drain, disable, upgrade, revoke | Destroy in-flight state without policy |
| Binding manager | Bind app + tenant + capability + provider + grant | Share credentials or app state |
| Policy/authority | Validate grants and effects at use time | Trust caller-supplied tenant IDs |
| Worker catalogue / workforce adapter | Reconcile local workers and Horizon-assigned remote workers | Become a second global workforce authority or issue remote workforce leases |
| Scheduler | Async task lifecycle and task-specific execution leases | Confuse a Horizon workforce lease with a task lease or execute without destination authorization |
| Event fabric | Progress, completion, failure and subscription | Leak cross-tenant event payloads |
| Resource manager | CPU, memory, concurrency, storage and rate quotas | Permit unbounded provider allocation |
| Persistence adapter | Durable records, checkpoints and recovery | Claim durability without SSDB qualification |
| Network/session | Authenticated sessions and remote provider links | Treat lab transport as production ANP |
| Audit/observability | Append-only security-relevant events and metrics | Log bearer secrets or private payloads |
| Bootstrapper | Provision app dependencies and bindings | Mark app ready before required gates pass |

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

## 7. Workforce catalogue and worker sources

Mini Horizon maintains one zone-local, execution-facing worker catalogue with two distinct sources:

- **Local/system workers:** owned and managed inside the zone. They use local system capacity; lease-out/export is disabled by default. They can receive Mini Horizon task-execution leases without an Arcum Horizon workforce lease.
- **Remote/leased workers:** owned outside the zone and made available only through an exact Arcum Horizon assignment and valid, time-bounded workforce lease for this tenant and zone.

Arcum Horizon owns global worker definitions, remote workforce inventory, assignment and workforce lease issue/renewal/revocation. Mini Horizon owns local worker registration, local capacity, the zone-local catalogue projection, scheduling and task execution leases. The catalogue must keep worker type, worker instance, source, assignment, workforce lease, task execution lease, health evidence and execution receipt as separate records.

**Two lease layers are mandatory:**

1. Horizon workforce lease: authorizes/reserves a remote worker for a zone until expiry or revocation.
2. Mini Horizon execution lease: reserves a worker for one task attempt with a fenced generation and deadline.

A task lease cannot outlive the usable workforce lease. Horizon connectivity loss cannot extend a remote lease. A healthy or connected worker is not thereby authorized. Local/remote fallback is permitted only when explicit placement and effect policy allows it. See [Workforce Integration](WORKFORCE-INTEGRATION.md) for the proposed contract and acceptance tests.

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
