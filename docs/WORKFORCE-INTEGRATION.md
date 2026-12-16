# Remote Workforce Catalogue and Arcum Horizon Integration

**Document status:** proposed V2 contract; requires architecture review.
**Implementation status:** not implemented or qualified.
**Authority:** Arcum Horizon owns global workforce inventory and remote zone assignments. Mini Horizon owns its native host resource accounting, local execution scheduling and the verified zone-local projection of remote assignments.

## 1. Purpose and scope

This document specifies only the **remote workforce boundary**. It does not define Mini Horizon's application-client catalogue or capability/provider catalogue.

Mini Horizon has three separate concerns:

1. **Application-client catalogue:** apps such as Terminal V4 registered with this Mini Horizon instance, including app identity, manifest, requested capabilities, bindings and lifecycle.
2. **Capability/provider catalogue:** capability contracts and eligible built-in, installed or remote provider implementations that can satisfy app requirements.
3. **Remote workforce projection:** external worker instances assigned to this zone by Arcum Horizon under explicit workforce leases.

Mini Horizon's own host is its built-in, default execution target. It is not a worker instance, is not listed in the remote workforce projection and does not require an Arcum Horizon workforce lease. Native execution uses locally measured host resources and local task reservations/fencing.

Remote/leased workers are optional federated capacity. They are owned or managed outside the Mini Horizon host and may be scheduled only while the exact Horizon assignment and workforce lease remain valid.

The same scheduler serves the native host and optional remote workers, but their ownership, authorization and lifecycle are distinct.

## 2. Authority and ownership

| Concern | Authority |
|---|---|
| Application-client registration and app lifecycle | Mini Horizon instance |
| Capability/provider catalogue and app-scoped bindings | Mini Horizon instance, subject to canonical authorization |
| Native host identity, capacity and local reservations | Mini Horizon host/runtime |
| Global remote worker types/catalogue and workforce policy | Arcum Horizon |
| Remote worker ownership and global availability | Arcum Horizon / owning worker service |
| Assignment of a remote worker to a zone | Arcum Horizon |
| Remote workforce lease issue, renewal, revocation | Arcum Horizon |
| Zone-local projection of assigned remote workers | Mini Horizon remote workforce adapter |
| Per-task reservation/fencing | Mini Horizon scheduler; native local reservation or remote task lease as appropriate |
| Operation permission and effect authorization | Canonical Auth/AMF and destination authority, not catalogue membership |
| Remote worker health/evidence | Worker health source and Sentinel evidence; health is not authorization |

Arcum Horizon's assignment and lease are authoritative for remote workforce entitlement. Mini Horizon's remote workforce projection is a scheduling view/cache, never a way to create or extend that entitlement.

A worker being discovered, listed, healthy, assigned or connected does not by itself authorize an operation.

## 3. Catalogue model

Keep these records separate:

1. **Worker type:** versioned definition of what a class of remote worker can do.
2. **Remote worker instance:** one externally owned process, device or host identity.
3. **Zone assignment:** Arcum Horizon's exact assignment of a remote worker instance to a tenant and zone.
4. **Workforce lease:** Arcum Horizon's time-bounded permission/reservation for that remote worker to serve this zone.
5. **Remote task execution lease:** Mini Horizon's task-specific, fenced reservation of that remote worker for one execution attempt.
6. **Capacity/health observation:** timestamped remote capacity and health facts; never a grant.
7. **Execution receipt:** signed or otherwise authenticated evidence of the attempt and its outcome.

The Mini Horizon native host, application clients and capability/provider catalogue are separate concepts and are not records in this remote workforce catalogue.

A type definition is not an instance. An instance is not an assignment. An assignment is not a valid lease. A workforce lease is not a task execution lease. None substitutes for a grant.

## 4. Source-specific records

### Native host execution (not a workforce entry)

Mini Horizon's native host execution provider is not modelled as a worker instance. Do not create a synthetic local worker record, a workforce assignment or a workforce lease for the Mini Horizon host. Track host capacity, installed execution capabilities, health, concurrency and local task reservations in the native resource/execution subsystem. The scheduler may choose this target by default after app binding, authorization, capability, qualification, quota and policy checks.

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

Native host execution does not depend on a Horizon workforce lease. It still requires local host identity, capability eligibility, health, quota, app binding and canonical operation authorization. Native host status must not be used to bypass grants.

## 10. Initial acceptance tests

- Native host execution is available without a Horizon workforce lease and is not represented as a workforce worker.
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
