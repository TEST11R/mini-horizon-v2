# Capability Model

## 1. Definitions

- **Capability:** a named, versioned contract describing an ability available to applications (for example persistence, messaging, device discovery or task execution).
- **Provider:** a concrete implementation of one or more capability contracts.
- **Binding:** an app- and tenant-scoped association between a consumer and a selected provider under a grant.
- **Grant:** an authorization decision defining permitted operations, scope, conditions and expiry.
- **Lease:** time-bounded reservation of resources. V2 distinguishes an Arcum Horizon **workforce lease** (remote worker assigned to a zone) from a Mini Horizon **execution lease** (one worker reserved for one task attempt). A workforce lease is not an execution lease.
- **Descriptor:** signed metadata describing a capability or provider. A descriptor is not an authorization grant.

A crate is an implementation boundary, not automatically a capability. A capability may be implemented by multiple crates or external services; one provider may implement multiple capability contracts.

## 2. Capability descriptor

Proposed logical schema (field names are design-level, serialization is not yet frozen):

```yaml
capability:
  id: arcum.communication.messaging
  contract_version: 1.0.0
  display_name: Messaging
  category: communication
  operations:
    - message.send
    - message.receive
  effects:
    - external
  dependencies:
    - capability: arcum.identity.principal
      version: ^1.0
  permissions:
    - messaging.send
  resources:
    concurrency: 64
    memory_mb: 128
    request_bytes_max: 65536
  lifecycle:
    provider_kind: isolated
  qualification:
    level: inspected
    evidence: []
```

Required descriptor metadata:
- Stable reverse-domain capability ID.
- Contract version and compatibility policy.
- Operation names and typed input/output schemas.
- Effect classification and required permissions.
- Dependencies with version constraints and optionality.
- Resource bounds and timeout/cancellation semantics.
- Provider kind, supported deployment modes and platform constraints.
- Health/readiness checks.
- Qualification level and immutable evidence references.
- Publisher identity, signature and descriptor digest.

## 3. Provider descriptor

A provider descriptor identifies an implementation independently of the capability contract:
- Provider ID and provider version.
- One or more capability IDs and supported contract versions.
- Native, isolated-process or remote execution class.
- Artifact digest, publisher/signature and provenance.
- Configuration schema and secret references (never secret values).
- Resource profile, concurrency and isolation policy.
- Startup, health, drain, shutdown and upgrade behavior.
- Supported platforms and deployment locations.
- Qualification and evidence.

Multiple providers may satisfy one capability. The resolver chooses only providers that meet version, policy, locality, health, resource and qualification constraints.

## 4. State dimensions

Never collapse these into one boolean:

| Dimension | Example values |
|---|---|
| Registry | absent, registered, rejected, withdrawn |
| Lifecycle | disabled, starting, enabled, draining, stopped, failed |
| Health | unknown, healthy, degraded, unhealthy |
| Qualification | unreviewed, inspected, tested, qualified, production-approved |
| Availability | available, capacity-limited, unavailable |
| Consumer binding | requested, resolved, authorized, bound, ready, expired, revoked |
| Grant | denied, active, expired, revoked |

A provider can be registered but disabled, enabled but unhealthy, healthy but unqualified, or qualified but unavailable. An application can discover a capability without being granted it.

## 5. Binding identity and isolation

A binding is scoped to:
- application principal;
- tenant principal;
- capability ID and contract version;
- provider ID and provider version;
- grant/policy revision;
- configuration reference;
- resource quota and lease;
- binding generation and lifecycle state.

Do not accept a tenant identifier from an untrusted app request as proof of tenant identity. Resolve tenant context from authenticated principal and server-side binding. Every task, event, result, secret reference and audit record inherits this scope.

## 6. Dependency resolution

Resolver inputs:
- application manifest requirements;
- compatible capability contract versions;
- eligible provider descriptors;
- dependency constraints;
- deployment/platform constraints;
- qualification policy;
- resource availability;
- tenant/app policy.

Resolver output is a deterministic, explainable plan containing selected providers, dependency DAG, conflicts, resource estimates and reasons for exclusions. Detect cycles, missing dependencies, incompatible ranges, duplicate singleton conflicts and impossible resource requests. Resolution does not install or execute providers.

Optional dependencies must be explicit. A required dependency failure blocks app readiness; an optional dependency failure is surfaced as degraded functionality.

## 7. Native execution, providers and remote workforce

Keep four identities distinct: application client, capability contract, provider implementation and remote worker instance. An application client such as Terminal V4 is registered with Mini Horizon and receives app-scoped bindings; it is not a worker. A capability describes an ability, while a provider implements it. Mini Horizon's built-in Host Execution Provider is the native execution target and is not a worker instance in a workforce catalogue.

Mini Horizon executes eligible tasks on its own host using local resource accounting and a fenced task reservation. This native path does not require an Arcum Horizon workforce lease. It still requires authenticated app identity, binding, grant, capability/operation eligibility, health, qualification where required, resource quota and destination authorization.

Remote worker instances are separately owned execution capacity assigned to a zone by Arcum Horizon. Mini Horizon consumes an authenticated assignment and workforce lease; it cannot mint, extend or transfer that lease. A remote workforce lease identifies the exact worker, tenant, zone, assignment revision, allowed eligibility/capability scope, generation and expiry. A Mini Horizon task execution lease identifies the individual task attempt and cannot outlive the remote workforce lease's usable validity.

The two leases have separate issuers, IDs, state machines, revocation semantics and audit events. They apply to remote-worker execution; native host reservations are local scheduler state, not workforce leases. See [Workforce Integration](WORKFORCE-INTEGRATION.md).

## 8. Lifecycle operations

Provider lifecycle commands:
- register / validate descriptor;
- install artifact (only from verified source);
- enable / start;
- health check;
- drain;
- disable / stop;
- upgrade / rollback;
- revoke / withdraw.

Operations must be idempotent and generation-fenced. Upgrade flow: verify new artifact and contract compatibility, prepare new instance, health-check, move new bindings, drain old instance, retain rollback evidence, then retire old instance. A breaking contract change requires a new major contract version.

## 9. Capability API

Application-facing API should expose typed handles rather than raw provider addresses or credentials. Conceptual interface:

```rust
trait CapabilityClient {
    async fn invoke(
        &self,
        operation: Operation,
        input: Payload,
        options: InvokeOptions,
    ) -> Result<TaskHandle, SubmitError>;
}

trait TaskHandle {
    async fn events(&self) -> EventStream;
    async fn result(&self) -> Result<Payload, TaskError>;
    async fn cancel(&self) -> Result<(), CancelError>;
}
```

This is illustrative only; actual Rust traits, async runtime and object model require an ADR. For cross-process providers, use a versioned wire protocol, not Rust trait objects.

## 10. Capability families (initial taxonomy)

These are categories to map, not claims of implementation:
- Identity and authorization.
- Persistence and data access.
- Communication and messaging.
- Discovery and service registry.
- Compute and task execution.
- Agent and model execution.
- Device and edge coordination.
- Eventing and workflow orchestration.
- Observability and audit.
- Security and isolated effects.
- External integrations (including MCP).

## 11. Governance

- No provider may self-assign grants.
- A capability descriptor cannot grant itself permission.
- App manifest requests are not grants.
- Dependency resolution cannot expand authority.
- Provider health cannot override qualification.
- A workflow ticket cannot widen the caller's capabilities.
- Revocation must stop new operations and define treatment of in-flight tasks.
- All state transitions affecting authority are audited.
