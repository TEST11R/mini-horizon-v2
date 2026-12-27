# Original Mini Horizon → V2 Migration Map

**Baseline:** `TEST11R/mini-horizon`, CP-012 architecture and follow-on commit `8c6eac00625513edde083085932838b2d23b0104` (2026-12-15).  
**Purpose:** disposition map, not a claim that any code has been migrated.

Disposition labels:
- **REUSE:** retain design/code after review and contract alignment.
- **ADAPT:** useful implementation, but ownership/API/lifecycle must change.
- **WRAP:** preserve independent upstream authority behind a V2 adapter.
- **REPLACE:** original component is a placeholder, insufficient boundary or unsuitable shape.
- **HOLD:** retain as research/lab evidence; do not expose as production capability.
- **RETIRE:** avoid carrying forward as a separate subsystem unless a concrete need is demonstrated.

## 1. Crate-by-crate disposition

| Original crate | Current role | V2 disposition | Target owner |
|---|---|---|---|
| `mh-contracts` | Deployment, identity, effect and bounded-name types | ADAPT | `v2-contracts` |
| `mh-profile` | Network profile negotiation; hybrid still unwired | ADAPT/HOLD | `network-profile` |
| `mh-session` | Generation fencing, heartbeat, quota and reconnect behavior | REUSE/ADAPT | `session-runtime` |
| `mh-relay` | Enrollment, trust, offers, capacity and reservations | ADAPT | `routing-provider` |
| `mh-agent` | Agent identity, groups, credentials, budgets and audit | WRAP/ADAPT | `identity` + `agent-provider` |
| `mh-workload` | Local scheduler, dependencies, leases, retry, cancellation | REUSE/ADAPT | `execution-runtime` |
| `mh-central` | In-memory app, peer, policy and service metadata | ADAPT/REPLACE storage | `control-plane` |
| `mh-anp` | Canonical ANP draft control; transport closed | WRAP/HOLD | `anp-adapter` |
| `mh-zero` | Unqualified ZERO adapter; denies execution | WRAP/HOLD | `zero-adapter` |
| `mh-ssdb` | SSDB provenance and qualification boundary | WRAP | `persistence-adapter` |
| `mh-amf` | Canonical AMF Guard, catalogue and workflow planning | WRAP | `amf-adapter` |
| `mh-sdk` | Runtime composition root; production constructor refuses | REPLACE/EVOLVE | `runtime-host` + `application-sdk` |
| `mh-link` | Laboratory TCP and logical streams | HOLD | transport lab |
| `mh-mcp` | Connector lifecycle, approval, quota and inert dispatch | ADAPT | `mcp-provider` |
| `mh-sidecar` | Authenticated loopback status; execution refused | ADAPT | `sidecar-host` |
| `mh-effect` | Remote effect gate; executor absent | REUSE/ADAPT | `effect-boundary` |
| `mh-release` | ML-DSA-65 release artifacts and lab rollback | ADAPT | `release-manager` |
| `mh-host` | Host classification; section 17 remains false | ADAPT | `host-identity` |
| `mh-product` | Terminal V4 attach refusal | RETIRE as product-specific core | app bootstrapper |
| `mh-hybrid` | Loopback hybrid TLS used by horizon-mcp | HOLD/WRAP | transport provider |
| `mh-quic` | Laboratory loopback QUIC | HOLD | transport lab |
| `horizon-peer` | Laboratory peer process | ADAPT after topology review | `runtime-node` |
| `horizon-central` | Loopback inspection/control process | REPLACE/ADAPT | `control-plane-service` |
| `horizon-mcp` | External MCP process using hybrid TLS | ADAPT | isolated MCP provider host |

## 2. Existing capabilities that can be harvested

- **Task scheduling:** priority queue, dependency state, worker registration, generation-fenced leases, retries, idempotency and cancellation. Rework around durable task state and async API.
- **Session safety:** heartbeat priority, generation fencing, quotas and stale-session closure.
- **Relay selection:** application-scoped offers, generation checks, capacity reservation and explicit hop trust.
- **Agent controls:** credential versioning, revocation, tenant-scoped groups, capability intersection, budget and audit.
- **Central freshness:** stale policy rejection and fail-closed behavior when control link is down.
- **MCP connector governance:** multiple connector records, tenant/app scoping, credential rotation/revocation, catalogue revision and approval invalidation, quotas.
- **Effect boundary:** explicit requirement for ANP, ZERO, AMF Guard and application authority; no executor is linked.
- **Release provenance:** signed artifact concepts and rollback evidence.

These are candidate source patterns, not automatically qualified V2 providers.

## 3. Existing gaps that V2 must address

- No general capability descriptor registry or provider catalogue.
- No general provider lifecycle or independent enable/disable/upgrade process.
- No general dependency resolver.
- No app-to-capability binding and lease model.
- No app bootstrapper or manifest-driven provisioning.
- No unified async task API across capabilities.
- Scheduler is local and in-memory; off-box execution is refused.
- Control-plane records are in-memory; latest follow-on hardening is not durable.
- No production ANP transport; `ANP_READY=false`.
- ZERO adapter does not grant execution.
- SSDB engine is not qualified.
- MCP manager has no remote listener or actual external tool execution.
- Terminal V4 source is not imported by original `mh-product`.
- No two-host acceptance.

## 4. AMF WRAP implementation boundary

mh-amf remains WRAP, not REIMPLEMENT. V2 now exposes src/amf_adapter.rs and the documented [AMF adapter contract](AMF-ADAPTER-CONTRACT.md). Its canonical port maps to the upstream LaboratoryGuard::authorize, LaboratoryGuard::revoke, and mh_amf::workflow::plan_workflow contracts. The adapter deliberately has no local Guard store or local workflow executor.

The adapter can digest and project a trusted AMF service snapshot into versioned V2 capability/provider records. These records are descriptive only. Imported providers stay unqualified and cannot be enabled by projection. The adapter requires a monotonically advancing catalogue generation and canonical policy revision together, so a catalogue change invalidates older approvals. Each invocation also needs canonical Guard approval and the pre-existing destination effect boundary. Workflow plans remain proposals and each step must be authorized separately.

The current V2 branch contains the fail-closed port interface and adapter tests, not a concrete production CanonicalAmfPort implementation. The upstream mh-amf source and private canonical dependency graph are pinned separately; no test double is presented as a live Guard or SSDB qualification.

## 5. Preserve the authority distinctions

| Record or mechanism | What it means | What it does not mean |
|---|---|---|
| App registration | App is known to control plane | App is authorized to execute |
| Service advertisement/digest | Service metadata is discoverable | A grant or capability binding |
| Agent group membership | Agent belongs to a tenant-scoped group | Additional capability authority |
| Workflow plan/ticket | Proposed ordered work | Permission to execute |
| Relay offer/reservation | Routing capacity metadata | Destination authorization |
| Connector discovery | Tool metadata found | Tool approved or callable |
| Connector approval | Local governance state | AMF Guard grant by itself |
| Laboratory socket | Local transport works | ANP or production network qualification |
| Signed artifact | Artifact authenticity evidence | Runtime or installer qualification |

## 6. Recommended migration strategy

1. Freeze the original source as the reference baseline; continue its own qualification separately.
2. Write V2 contracts first; use adapters for canonical upstream systems.
3. Port the scheduler and session/relay safety logic only after behavior-level tests are defined.
4. Introduce capability registry, provider lifecycle and app binding as new V2 primitives.
5. Implement bootstrapper against fake/in-memory providers before any real external execution.
6. Integrate persistence and authorization through canonical adapters.
7. Introduce isolated providers and remote execution only after security gates pass.
8. Migrate Terminal V4 as the first application; do not make Terminal-specific behavior part of the runtime core.

## 7. Source evidence and caveats

Original source architecture: https://github.com/TEST11R/mini-horizon/blob/main/ARCHITECTURE.md  
Original workspace: https://github.com/TEST11R/mini-horizon/blob/main/Cargo.toml  
Original latest checkpoint: https://github.com/TEST11R/mini-horizon/blob/main/checkpoints/LATEST.md  
M14 connector design: https://github.com/TEST11R/mini-horizon/blob/main/docs/M14-MULTI-MCP.md

The original CP-012 recorded 117 passing local tests. The December 15 follow-on commit added four regression tests that were not run in the reviewed checkpoint. No original milestone was qualified; production construction, ANP transport, ZERO execution, SSDB engine qualification and two-host acceptance remained closed. V2 inherits none of those qualifications.
