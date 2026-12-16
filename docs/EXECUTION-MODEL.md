# Shared Asynchronous Execution Model

## 1. Requirement

Mini Horizon provides one shared execution service. Applications do not create independent schedulers for every capability. Capabilities may have provider-specific worker pools, but task identity, policy enforcement, lifecycle, observability, cancellation and quota accounting are governed consistently.

## 2. Async contract

Submission is short-lived and returns a task ID/handle. The caller can then observe progress, retrieve the terminal result or cancel independently.

Conceptual lifecycle:

```text
SUBMITTED -> VALIDATING -> QUEUED -> LEASED -> RUNNING
      |           |          |        |         |
      v           v          v        v         v
   REJECTED     DENIED     EXPIRED  RETRYING  SUCCEEDED
                                          |    FAILED
                                          |    CANCELLED
                                          v
                                        QUEUED
```

Terminal states are immutable. Retries create attempt records under the same logical task with new attempt/generation identifiers.

## 3. Task envelope

Every task carries server-derived:
- task ID, tenant ID, app ID and deployment/binding generation;
- capability ID, provider ID and operation;
- authenticated caller principal and grant reference/revision;
- idempotency key and request digest;
- priority, deadline, cancellation token and retry policy;
- resource reservation and effect classification;
- payload reference, schema version and maximum input/output sizes;
- audit correlation ID and trace context.

Caller-supplied tenant/app fields are not trusted. They are compared against authenticated context or ignored.

## 4. Execution pipeline

1. Validate task envelope and payload schema.
2. Resolve binding and verify its generation is current.
3. Re-check grant, operation, effect class and policy revision.
4. Enforce per-tenant/app/capability rate and concurrency quotas.
5. Check provider health, qualification and placement constraints.
6. Persist accepted task and idempotency record before dispatch when durable mode is qualified.
7. Lease task to a worker using a fenced lease generation.
8. Invoke provider with bounded deadline, payload and resources.
9. Stream progress events; enforce event size and rate limits.
10. Commit terminal result and audit record; release resources and lease.

## 5. Reliability semantics

- **At-least-once dispatch** may occur after worker crash; providers must support idempotency or declare non-retryable effects.
- **Exactly-once side effects are not assumed.** Use idempotency keys, deduplication and transactional outbox/inbox patterns where supported.
- Lease expiry does not prove the previous worker stopped. Fence stale workers and require destination-side idempotency.
- Cancellation is cooperative first, then provider termination according to isolation policy. Cancellation is not rollback of an already committed external effect.
- Retries are bounded by attempts, deadline, backoff and policy. Never retry a non-idempotent external effect automatically.
- Result payloads should be size-limited and stored by reference for large outputs.
- Event delivery semantics (at-most-once/at-least-once, replay window) must be explicitly selected per event family.

## 6. Resource accounting

Quotas are hierarchical: global runtime -> node -> tenant -> app -> capability binding -> task. Track CPU, memory, concurrency, network, storage, rate, queue depth, payload bytes and execution time. Reservations must be released on failure, cancellation, timeout and provider death. Prevent one tenant from starving shared providers.

## 7. Worker and provider placement

Workers advertise supported capability contracts, provider version, health, locality, resource capacity and qualification evidence. Scheduler selection filters by authorization and policy first, then compatibility, locality and capacity. A worker registration or placement suggestion never authorizes an operation.

## 8. Worker sources, workforce leases and task leases

The scheduler consumes one candidate interface but must preserve source ownership:

- Local/system workers are owned by the zone and use local system capacity. Lease-out/export is disabled by default. They can be scheduled without a Horizon workforce lease, subject to local identity, health, capability, grant and quota checks.
- Remote workers are eligible only when Arcum Horizon has assigned the exact worker instance to this tenant and zone and the current workforce lease is authenticated, unexpired, unrevoked and fresh.

Keep the two reservation layers separate. The Horizon workforce lease makes a remote worker available to a zone; the Mini Horizon execution lease reserves it for one task attempt. The execution lease carries a separate ID and fencing generation and cannot exceed the workforce lease's usable validity. Expiry/revocation blocks new dispatch even if a socket is connected. A stale worker cannot complete or commit over a newer attempt.

Placement policy may be local-only, remote-only, local-preferred, remote-preferred or policy-driven. No automatic local/remote fallback is allowed unless the task's grant, data-residency, effect, cost and application policy explicitly permits both. Horizon outage never extends a remote lease; fresh reconciliation is required after reconnect. See [Workforce Integration](WORKFORCE-INTEGRATION.md).

## 9. Persistence and recovery

Use SSDB GRID through the canonical adapter once its engine and crash/recovery behavior are qualified. Persist task state transitions, attempts, leases, idempotency records, event cursors and result references. Define recovery reconciliation for orphan leases, stale generations, duplicate completions and partially written results.

Until durable persistence is qualified, the runtime must clearly expose laboratory/in-memory mode and must not claim durable task recovery.

## 10. Initial implementation sequence

- Fake provider and in-memory scheduler contract tests.
- Async SDK handle and event stream.
- Per-tenant/app quota and cancellation tests.
- Fenced worker leases and idempotency.
- Durable persistence adapter and crash/restart tests.
- Isolated provider host and IPC.
- Remote provider dispatch after ANP/AMF/ZERO gates qualify.
