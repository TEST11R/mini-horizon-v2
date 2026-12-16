# Workforce Catalogue and Arcum Horizon Integration

**Document status:** proposed V2 contract; requires architecture review.
**Implementation status:** not implemented or qualified.
**Authority:** Arcum Horizon owns global workforce inventory and remote zone assignments. Mini Horizon owns its local worker inventory and local execution scheduling.

## 1. Purpose

Mini Horizon maintains one execution-facing worker catalogue for its zone. The catalogue presents eligible local workers and remote workers assigned to the zone by Arcum Horizon through an explicit workforce lease.

The catalogue is a reconciled view of worker definitions, worker instances, local capacity and remote assignments. It is not a second global workforce authority.

Two worker sources are supported:

- **Local/system workers:** workers managed inside the Mini Horizon zone. They use local system capacity and are not offered for outbound/global leasing by default. Their lease-out/export setting is disabled. They may receive local task-execution leases from Mini Horizon.
- **Remote/leased workers:** workers owned or managed outside the zone and assigned to it by Arcum Horizon. Mini Horizon may use them only while the exact Horizon assignment and workforce lease remain valid.

Both sources can serve application tasks through the same scheduler, but their ownership, authorization and lifecycle are distinct.

## 2. Authority and ownership

| Concern | Authority |
|---|---|
| Global worker type/catalogue and workforce policy | Arcum Horizon |
| Remote worker ownership and global availability | Arcum Horizon / owning worker service |
| Assignment of a remote worker to a zone | Arcum Horizon |
| Remote workforce lease issue, renewal, revocation | Arcum Horizon |
| Local worker registration and local capacity | Mini Horizon zone |
| Local worker export/lease-out | Disabled by default; requires a separate explicit Horizon policy if ever supported |
| Zone-local execution queue and task scheduling | Mini Horizon |
| Per-task execution lease and attempt fencing | Mini Horizon |
| Operation permission and effect authorization | Canonical Auth/AMF and destination authority, not catalogue membership |
| Worker health/evidence | Worker health source and Sentinel evidence; health is not authorization |

Arcum Horizon's catalogue/assignment is authoritative for remote workforce entitlement. Mini Horizon's catalogue is a local projection/cache for scheduling, never a way to create or extend that entitlement.

A worker being discovered, listed, healthy, assigned or connected does not by itself authorize an operation.

## 3. Catalogue model

Keep these records separate:

1. **Worker type:** versioned definition of what a class of worker can do.
2. **Worker instance:** one actual process, device, host or remote worker identity.
3. **Worker source:** `local_system` or `horizon_leased`.
4. **Zone assignment:** Arcum Horizon's exact assignment of a remote worker instance to a tenant and zone.
5. **Workforce lease:** Arcum Horizon's time-bounded permission/reservation for that worker to serve this zone.
6. **Execution lease:** Mini Horizon's task-specific, fenced reservation of a worker for one execution attempt.
7. **Capacity/health observation:** timestamped capacity and health facts; never a grant.
8. **Execution receipt:** signed or otherwise authenticated evidence of the attempt and its outcome.

A type definition is not an instance. An instance is not an assignment. An assignment is not a valid lease. A workforce lease is not a task execution lease. None substitutes for a grant.

## 4. Source-specific records

### Local/system worker

Minimum logical fields:

- zone and local worker identity;
- worker type, contract version and artifact digest;
- local owner/provider identity;
- supported capabilities and operations;
- local resource profile and concurrency;
- health/readiness and last observation;
- lifecycle and qualification state;
- `source = local_system`;
- `lease_out_enabled = false`;
- local generation/fencing value.

Local workers may be leased internally to tasks by Mini Horizon. The disabled lease-out flag means the worker is not advertised as globally available and cannot be assigned to another zone through an implicit export path.

### Remote/leased worker

Minimum logical fields:

- authenticated remote worker identity and owning provider;
- worker type, contract version and artifact digest;
- `source = horizon_leased`;
- Arcum Horizon assignment ID and immutable assignment revision;
- tenant and exact destination zone;
- workforce lease ID, generation, issued-at and expiry;
- renewal/revocation status and last successful reconciliation;
- capability set, rank/eligibility class and resource profile;
- health evidence reference and observation time;
- current local execution capacity and in-flight count.

Do not accept these fields as caller assertions. They must be obtained from an authenticated Arcum Horizon control-plane response and verified against canonical Auth/AMF policy.

## 5. Two independent lease layers

### A. Workforce lease — Horizon to zone

This answers: **May this remote worker be made available to this Mini Horizon zone, and until when?**

The lease is bound to at least:

- worker instance identity and worker type/version;
- tenant and destination zone identity;
- assignment ID and revision;
- permitted capability/operation set or eligibility profile;
- resource/concurrency ceiling;
- lease generation, expiry and renewal rules;
- issuer and authenticated signature/credential context;
- revocation state.

Mini Horizon must reject wrong-zone, wrong-tenant, stale-revision, expired, revoked, replayed or incorrectly signed assignments. A local clock/freshness policy is required; clock uncertainty must fail closed for remote execution.

### B. Execution lease — Mini Horizon to task

This answers: **May this particular task attempt occupy this worker now?**

It is scoped to task ID, attempt ID, worker instance, binding/grant revision, execution generation, deadline and resource reservation. It is issued and fenced by Mini Horizon. The worker must reject stale generations and duplicate non-idempotent effects.

A workforce lease may cover many sequential task leases during its validity. A task lease must never outlive the workforce lease's usable validity window. Renewal of the workforce lease does not silently renew an existing task authorization; execution revalidates current authority.

## 6. Reconciliation and lifecycle

Remote worker assignment lifecycle:

`UNSEEN -> DISCOVERED -> ASSIGNMENT_VERIFIED -> LEASE_ACTIVE -> AVAILABLE`

Exceptional/terminal transitions include:

`STALE | EXPIRED | REVOKED | DEGRADED | DRAINING | UNAVAILABLE`.

Rules:

- Reconcile with Arcum Horizon at startup and on a bounded refresh/renewal schedule.
- Apply updates monotonically using assignment revision and lease generation.
- Duplicate messages are idempotent; older revisions cannot overwrite newer state.
- Revocation immediately blocks new task leases. In-flight tasks follow the explicit revocation policy; never assume they are safe to continue.
- Expiry blocks new dispatch even if the worker remains connected or healthy.
- On Horizon connectivity loss, cached catalogue data may support display or read-only diagnostics only. It must not extend an expired lease or create new remote execution authority.
- Reconnect requires fresh reconciliation before remote dispatch resumes.
- A worker disconnect or heartbeat timeout changes availability; it does not erase assignment history or prove task termination.
- Drain before planned lease release; release reservations and preserve receipts.

## 7. Scheduling policy

The scheduler consumes a common candidate interface but retains source-specific checks.

1. Authenticate the application/task caller and derive tenant and zone from trusted context.
2. Resolve the requested capability and operation through the app's binding.
3. Obtain canonical grant/AMF decision for the exact operation and effect.
4. Filter local candidates by type/version, qualification, health, resource capacity and local policy.
5. Filter remote candidates by all local checks plus current Horizon assignment, workforce lease, exact tenant/zone, freshness and revocation status.
6. Apply the configured placement policy: local-only, remote-only, local-preferred, remote-preferred or explicit policy-driven selection.
7. Reserve capacity and issue a fenced Mini Horizon execution lease.
8. Revalidate destination authority immediately before the effect.
9. Record execution receipt and release the task reservation.

Do not silently fall back between local and remote execution if the operation's security, data-residency, cost or effect policy does not explicitly permit both. A placement preference is not a permission.

## 8. Arcum Horizon integration boundary

Mini Horizon should use a narrow workforce adapter, not import or duplicate Arcum Horizon's global registry implementation.

The adapter contract needs authenticated, versioned operations equivalent to:

- list/get worker type definitions relevant to a zone;
- list current assignments for the authenticated zone;
- verify/refresh a workforce lease;
- acknowledge assignment acceptance or rejection;
- renew a lease when permitted;
- receive or poll revocation and assignment revision changes;
- report bounded worker/lease status and execution receipts where the Horizon contract requires them.

Exact wire schemas, signing envelope, transport and endpoint names must be taken from the reviewed Arcum Horizon implementation and canonical Auth/ANP/AMF contracts. Do not invent a parallel protocol or assume that the current HZ-001 draft registry already implements these operations.

Arcum Horizon repository currently describes workforce allocation as H07 and marks it open. HZ-001's Rust catalogue is a draft in-memory metadata projection; it is not yet a persistent worker-instance registry or lease issuer. Mini Horizon remote-worker integration therefore remains blocked on the actual Horizon/Auth/AMF/ANP contracts and qualification gates.

## 9. Failure behavior

Remote dispatch is denied when any of the following is true:

- Horizon assignment missing, malformed, unauthenticated or for another tenant/zone;
- workforce lease expired, revoked, stale or outside the allowed freshness window;
- assignment revision or generation regresses;
- worker identity, artifact or contract version does not match the assignment;
- health is stale/unhealthy or capacity cannot be established;
- capability, rank, grant, residency or operation policy does not match;
- canonical destination authorization or required ANP gate is unavailable;
- required audit/receipt persistence is unavailable.

Local workers do not depend on a Horizon workforce lease, but still require local identity, capability eligibility, health, quota, app binding and canonical operation authorization. Local status must not be used to bypass grants.

## 10. Initial acceptance tests

- Local worker is schedulable without a Horizon workforce lease.
- Local worker cannot be exported or assigned to another zone when lease-out is disabled.
- Remote worker cannot be scheduled without an authenticated current Horizon assignment and lease.
- Wrong tenant, wrong zone, wrong worker, wrong type/version and stale revision are denied.
- Expiry and revocation block new task leases, including while the worker socket remains connected.
- Horizon outage never extends a remote lease.
- Reconnect requires fresh reconciliation; replayed/older assignments are rejected.
- Workforce lease and execution lease have distinct IDs, generations, expiry and audit events.
- Task lease cannot exceed usable workforce lease validity.
- Stale worker completion cannot overwrite a newer attempt.
- Local/remote fallback occurs only when explicit placement and effect policy permits it.
- One tenant cannot observe another tenant's worker metadata, health, tasks or receipts.
- Every accepted, denied, renewed, revoked and completed transition has an auditable record.

## 11. Source references

- [Arcum Horizon architecture](https://github.com/TEST11R/arcum-horizon/blob/main/docs/ARCHITECTURE.md)
- [Arcum Horizon v3.7 source inventory](https://github.com/TEST11R/arcum-horizon/blob/main/docs/V37-SOURCE-INVENTORY.md)
- [Arcum Horizon HZ-001 checkpoint](https://github.com/TEST11R/arcum-horizon/blob/main/checkpoints/LATEST.md)
- [Arcum Horizon workforce milestone H07](https://github.com/TEST11R/arcum-horizon/blob/main/pipeline/milestones.json)

This document defines a proposed Mini Horizon V2 integration contract. It does not claim that the integration, lease protocol, scheduler or remote execution is implemented.
