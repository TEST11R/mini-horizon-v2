# Application Manifest and Bootstrapper

See the [client app developer quickstart](CLIENT-APP-QUICKSTART.md) for the Rust APIs and runnable native example. The phases and YAML below describe the design, not a claim of live integration.

## 1. Purpose

The bootstrapper turns an application declaration into an explicit, auditable set of capability bindings. It is the composition mechanism between applications and Mini Horizon. It does not run arbitrary app code or grant permissions automatically.

## 2. Manifest example

Illustrative YAML; schema and signature envelope remain to be specified.

```yaml
apiVersion: horizon.arcum/v2
kind: Application
metadata:
  id: arcum.terminal
  version: 4.0.0
  publisher: arcum
spec:
  runtime:
    mode: sidecar
    startup_timeout_seconds: 60
  capabilities:
    required:
      - id: arcum.identity.principal
        version: ^1.0
        operations: [principal.resolve]
      - id: arcum.persistence.records
        version: ^1.0
        operations: [record.read, record.write]
      - id: arcum.execution.tasks
        version: ^1.0
        operations: [task.submit, task.observe, task.cancel]
    optional:
      - id: arcum.communication.messaging
        version: ^1.0
        operations: [message.send]
  resources:
    cpu_millicores: 500
    memory_mb: 512
    max_concurrent_tasks: 32
  policy:
    requested_permissions:
      - records.read
      - records.write
      - task.submit
```

The manifest declares requirements, not authority. A trusted publisher signature authenticates provenance; it does not approve every requested permission.

## 3. Bootstrap phases

1. **Authenticate:** verify app identity and manifest publisher/signature.
2. **Validate:** schema, API version, IDs, versions, resource bounds and allowed deployment mode.
3. **Resolve:** compute compatible provider set and dependency DAG.
4. **Authorize:** ask canonical policy/AMF boundary to evaluate each requested operation and scope.
5. **Plan:** produce an immutable plan with the selected capability contracts/providers, app-scoped bindings, quotas, native-host resource needs and startup order. The native host is the default execution target, not a worker-catalogue entry. Remote placement is included only when explicitly permitted by app and policy constraints and requires a current Arcum Horizon assignment/workforce lease.
6. **Reserve:** reserve bounded native-host resources and local task capacity as needed. A native reservation is not a workforce lease. For remote execution, keep the Horizon workforce lease distinct from the Mini Horizon task-execution lease; the bootstrapper cannot issue or extend Horizon leases.
7. **Provision:** install/start providers only when permitted; never execute unverified artifacts.
8. **Bind:** create scoped handles for this app and tenant.
9. **Verify:** run provider readiness checks and required dependency checks.
10. **Publish readiness:** report READY only when all required bindings are authorized, healthy and qualified for the target environment.
11. **Observe:** publish lifecycle events and audit records.

## 4. Bootstrap result

Return a structured report:
- app ID and deployment generation;
- manifest digest and version;
- selected provider/version for each requirement;
- resolved dependency graph;
- granted/denied operation scopes (without secret values);
- resource reservations and placement decision (native host or explicitly permitted Horizon-leased remote), with reasons for excluded options;
- workforce assignment and lease references only for remote workers (never secret values), kept separate from local host reservations and task execution lease IDs;
- required capability readiness;
- optional capability degradation;
- reasons for any blocked or denied requirement.

## 5. Failure and rollback

- Required dependency missing, denied, unqualified or unhealthy: bootstrap fails; app is not READY.
- Optional dependency unavailable: app may become DEGRADED if the app declares a safe fallback.
- Resource reservation failure: release all earlier reservations.
- Provider startup failure: stop newly started providers in reverse dependency order; preserve shared providers used by other apps.
- Binding failure: revoke partial bindings and release leases.
- Timeout/cancellation: generation-fence late completions; do not publish READY after cancellation.
- Restart: reconcile manifest, provider state, grants and leases idempotently before accepting app traffic.

## 6. Application lifecycle

```text
REGISTERED -> VALIDATING -> RESOLVING -> AUTHORIZING
      -> PROVISIONING -> BINDING -> VERIFYING -> READY
                                  |                |
                                  v                v
                               FAILED          DEGRADED
                                                   |
                                                   v
                                                DRAINING -> STOPPED
```

A new deployment generation fences late responses and old task handles. Application shutdown drains its own tasks and bindings; it must not shut down a provider still used by another application.

## 7. First application: Terminal V4

Terminal V4 should be the first real consumer, but its terminal-specific features remain in the application. The bootstrapper should bind shared identity, persistence, task execution, eventing, communication and connector capabilities as needed. Do not hardcode Terminal V4 inside the runtime.

Before integration, reconcile Terminal V4's existing integration register with the latest original Mini Horizon baseline. The original `mh-product` refusal is not a substitute for importing and testing Terminal V4 source.
