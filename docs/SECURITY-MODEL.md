# V2 Security and Trust Model

## 1. Security objective

Prevent an application, tenant, agent, connector or provider from gaining authority merely by being registered, discovered, scheduled, grouped, routed or able to reach a socket. Every operation is authorized at the destination boundary using authenticated identity and current policy.

## 2. Principal types

Human, application, tenant, device, service, workload, agent and provider identities are distinct. Principals may be related by verified claims, but one identity type must not be silently substituted for another.

Tenant context is derived from authenticated identity and server-side bindings. Never trust a tenant ID supplied in an arbitrary request body.

## 3. Authority chain

```text
authenticated principal
        |
app + tenant binding
        |
capability contract + operation
        |
canonical grant / AMF Guard decision
        |
provider/destination revalidation
        |
effect gate (ANP / ZERO / policy / app authority)
        |
bounded execution
        |
audit + result
```

Registry records, service catalogues, app manifests, agent groups, workflow plans, relay offers, worker catalogue entries, Horizon assignments and connector discovery are metadata or requests. None is a grant by itself. A valid workforce lease authorizes remote worker availability for a specific zone; it does not grant that worker permission to perform every task. Each task still requires canonical operation authorization at the destination.

## 4. Provider isolation

- Native providers are trusted code and must be built, reviewed and released with the runtime.
- Third-party and dynamically supplied providers run in separate processes by default.
- Provider IPC uses authenticated peer identity, versioned messages, bounded frames, deadlines and explicit operation allowlists.
- Apply OS-level user separation, filesystem restrictions, network policy, CPU/memory/process limits and syscall restrictions as available.
- Do not claim protection against host root unless an independently qualified isolation boundary (such as ZERO) actually provides it.
- Provider crash/restart must not corrupt registry or other tenant state.

## 5. Secrets

Store references to secrets, not plaintext values, in descriptors/manifests. Resolve secrets only for the authorized provider operation, minimize lifetime, prevent logs and crash dumps from containing them, rotate and revoke credentials, and scope each credential to one provider/app/tenant where possible.

## 6. Fail-closed conditions

Deny execution if identity is invalid, grant expired/revoked, binding generation stale, provider unqualified/unhealthy, policy stale, resource quota exceeded, required dependency unavailable, destination authorization missing, transport profile downgraded, or audit durability required but unavailable.

Control-plane outage policy must be explicit per operation. Cached metadata may support read-only discovery, but must not silently extend an expired grant or freshness window.

## 7. Workforce trust boundary

Distinguish native host execution from remote workforce use:

- Mini Horizon's own host is the native execution target, not a worker instance or workforce-catalogue member. Its CPU, memory, storage and capabilities are measured by local resource management. Native tasks require authenticated app identity, app-scoped binding, canonical grant, quota, capability eligibility and destination checks.
- Native task reservations and fencing are local scheduler state. They do not require or masquerade as Arcum Horizon workforce leases.
- Remote worker eligibility requires an authenticated Arcum Horizon assignment and current workforce lease bound to the exact worker, tenant and zone. Verify revision, generation, expiry, revocation and worker identity. Do not trust caller-supplied lease fields.
- A Horizon workforce lease is distinct from the Mini Horizon task execution lease. For remote attempts, task leases have separate IDs, generations and deadlines and cannot outlive workforce validity; stale generations are fenced.
- Health, heartbeat, connectivity and Sentinel evidence do not create authority. Control-plane outage cannot extend remote lease validity.
- Revoke/expire remote workforce authority before accepting new remote dispatch; in-flight task treatment follows explicit policy and is audited.

## 8. Audit

Record identity, app, tenant, capability, operation, provider, policy revision, task ID, decision, reason, generation, timestamps and result status. Never record bearer tokens, private keys, secret values or unrestricted payloads. Security-relevant mutations must fail if required audit persistence cannot be committed.

## 9. Threat boundaries

Threat model must separately consider malicious app, compromised provider, cross-tenant access, stale worker, replay, duplicate task, credential theft, control-plane compromise, network attacker, host administrator/root and hypervisor/provider. V2 must not claim protection against threats its isolation boundary does not cover.

## 10. External Arcum dependencies

- **Auth:** canonical principal/token verification; integration remains subject to access and contract review.
- **AMF:** canonical guard and service authorization; Mini Horizon must not invent a competing grant authority.
- **ANP:** authenticated distributed communication; no remote/federated execution until transport qualification.
- **SSDB GRID:** canonical persistence; no durability claims until engine, torn-page and recovery qualification.
- **ZERO:** isolated execution boundary; no protected execution claims until independent qualification.

## 11. Security qualification gates

Test tenant isolation, confused deputy, stale/replayed grants, revocation during execution, provider spoofing, IPC framing, path traversal, secret leakage, quota bypass, cancellation races, stale lease completion, event subscription leakage, process escape assumptions and recovery after crash. Two-host tests must use independently configured hosts and authenticated canonical ANP.
