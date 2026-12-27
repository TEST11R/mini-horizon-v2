# Mini Horizon V2 AMF Adapter Contract

**Status:** WRAP boundary and concrete canonical SSDB port implemented; live SSDB/Auth/effect/Gateway qualification remains open.
**Owner:** Mini Horizon V2.
**Upstream authority:** canonical AMF through the original Mini Horizon mh-amf wrapper.
**Implementation:** src/amf_adapter.rs; integration tests: tests/amf_adapter.rs.

## 1. Correct ownership hierarchy

Zero Horizon -> Mini Horizon V2 -> amf_adapter -> canonical AMF (mh-amf).

AMF remains a standalone infrastructure layer and SDK. Its adapter is a child component in the Mini Horizon V2 ecosystem, not a sibling subsystem of Mini Horizon. Zero Horizon and application clients consume it through V2 contracts. The application must not import AMF internals or create a competing AMF Guard.

Other Arcum systems retain their separate authority: Arcum Shield provides security enforcement, SSDB GRID owns persistent storage, Arcum Auth owns canonical identity/authorization under Arcum Horizon, and Arcum Zero owns protected execution. None of these authorities is duplicated by this adapter.

## 2. Canonical source baseline

The source recovered from TEST11R/mini-horizon is pinned at commit 8c6eac00625513edde083085932838b2d23b0104.

Relevant files:
- crates/mh-amf/src/lib.rs
- crates/mh-amf/src/workflow.rs
- crates/mh-amf/Cargo.toml
- docs/M14-MULTI-MCP.md
- checkpoints/LATEST.md

The mh-amf package delegates to four canonical AMF crates: amf-contracts, amf-core, amf-guard and amf-storage. The original Mini Horizon workspace pins TEST11R/arcum-amf at a71d5aa57d01c752aba6074050e9cb1c13415643. It also pins its other protocol dependencies separately. Do not replace these pins with a floating branch or fork their authority.

### Actual Guard API (correcting the builder prompt)

The checked-in mh-amf wrapper exposes:
- LaboratoryGuard::memory()
- LaboratoryGuard::open_ssdb(connection_file, table_name)
- LaboratoryGuard::insert(grant)
- LaboratoryGuard::authorize(scope, now_unix)
- LaboratoryGuard::revoke(scope)

There is no authorize_invocation method in this checked-in wrapper. The canonical call is LaboratoryGuard::authorize using amf_contracts::InvocationScope, and revocation is LaboratoryGuard::revoke. The V2 CanonicalAmfPort must map to those actual APIs.

The canonical invocation helper takes tenant, caller, service, operation, payload bytes, expiry, 16-byte nonce and policy revision. It stores the SHA-256 digest of the exact payload bytes in InvocationScope.argument_digest. The canonical scope fields are tenant, caller, service, operation, argument_digest, expires_at_unix, nonce and policy_revision.

The canonical Guard validates the exact scope, expiry, revocation and nonce replay. Its persistent implementation performs grant-version and nonce-consumption checks atomically through the canonical SSDB storage adapter. Storage and decoding failures deny; they must not become an allow. Canonical denials include InvalidScope, Expired, Revoked, ScopeMismatch and Replay.

LaboratoryGuard::memory uses MemoryKvStore, which is a test double. It is not an SSDB engine. open_ssdb is the production constructor and fails when the connection file or canonical store is unavailable. Neither constructor proves live service qualification by itself.

## 3. Canonical catalogue semantics

mh-amf::publish_metadata writes a ServiceRecord to the canonical ServiceCatalogue. A ServiceRecord carries tenant, service, provider, revision and metadata_digest. Publication is descriptive; it does not create a Guard grant.

The current mh-amf helper sets ServiceRecord.revision to 1 and computes metadata_digest from supplied metadata bytes. Therefore that field is not a sufficient monotonic catalogue generation for the complete V2 provider projection.

The canonical service registry separately describes service kind, tenant, app-router, operations, write operations, payload/result limits and public metadata. Service descriptors are scoped by tenant and app-router. Registry visibility is not authorization. A service manifest is LocalOnly and explicitly reports remote ANP and AGP as disabled in the inspected upstream implementation.

## 4. Canonical workflow semantics

mh-amf::workflow::plan_workflow delegates to amf_core::workflow::WorkflowPlanner::plan with a tenant/router-scoped ServiceRegistry.

The planner validates workflow identity and revision, step and dependency bounds, duplicate/self/unknown dependencies, cycles, exact registered service and operation, effect classification, required exact-action approval for writes, rejection of unexpected approval for reads, retry/timeout bounds and service payload/result quotas. It returns a deterministic topological plan and the exact steps that require approval.

A plan is only a proposal. The upstream mh-amf::workflow::execute_plan function always returns ExecutionRefusal::Closed in the inspected source. It does not invoke workflow runtime, dispatch or a worker. The V2 adapter preserves this closed boundary and adds no workflow executor.

## 5. V2 adapter contract

The V2 adapter owns the stable application-facing boundary while keeping the authority in canonical AMF.

### 5.1 Canonical port

CanonicalAmfPort is an injected trusted interface with:
- authorize(scope, now): maps to LaboratoryGuard::authorize.
- revoke(scope): maps to LaboratoryGuard::revoke.
- plan_workflow(definition): maps to mh-amf::workflow::plan_workflow using the canonical ServiceRegistry.

The concrete SsdbCanonicalAmfPort is implemented in canonical-runtime/src/lib.rs. It delegates invocation and revocation to the pinned mh-amf LaboratoryGuard and delegates workflow planning to mh_amf::workflow::plan_workflow using a fresh DurableServiceRegistry snapshot. It opens LaboratoryGuard, DurableServiceRegistry and DurableCatalogue against one pre-enrolled tenant SSDB table. No local Guard or planner is created.

The runtime reads the canonical durable service registry and matching durable metadata catalogue to build the V2 snapshot. The current upstream stores per-service revisions rather than one global policy revision, so the projector requires every active service record and its metadata record in a tenant/router snapshot to share the same non-zero revision. Any missing row, malformed record or revision mismatch fails closed. The V2 generation is separately supplied by the trusted publisher and remains a monotonic projection fence.

The runtime exposes build_adapter and refresh_catalogue to construct the V2 adapter with the concrete port and publish a fresh canonical snapshot. The ordinary AmfAdapter::without_backend remains deliberately fail-closed; production must explicitly construct and inject SsdbCanonicalAmfPort. The runtime's test fixture uses canonical MemoryKvStore only and does not qualify a live SSDB Rack.

The concrete port maps canonical Denial variants without converting any denial into success. Guard storage failures in the upstream authorize API are reported as a scope denial; revoke and catalogue/workflow storage failures are unavailable. All paths fail closed.

### 5.2 Catalogue generation and digest

AmfCatalogueSnapshot is supplied by a trusted canonical catalogue projector. It is bounded to 128 services and 64 operations per service. It validates canonical identifier and operation shapes, 64-character metadata digests, and service quotas.

The adapter computes a deterministic SHA-256 digest over tenant, app-router, adapter generation, canonical policy revision and sorted complete service/operation metadata. Observation time and expiry control freshness but are not part of the metadata digest, so refreshing an unchanged generation does not mutate the digest.

The adapter generation is a monotonic fence owned by the trusted projection boundary. It is distinct from the upstream ServiceRecord revision, which the current helper fixes at 1. When catalogue contents change, the generation must increase and the canonical policy_revision must also increase. This is mandatory because the upstream InvocationScope contains policy_revision but does not contain the adapter generation or digest. A generation change without a policy revision increase is rejected. Reusing a generation with changed metadata is rejected.

Snapshots are rejected if they are expired, future-dated, older than the configured freshness limit, malformed or over quota. The default freshness limit is 300 seconds.

### 5.3 V2 registry projection

project_into_v2 converts a tenant/router-scoped snapshot into versioned V2 CapabilityDescriptor and ProviderDescriptor entries. Service and operation identifiers are mapped to stable hash-derived V2 IDs while the canonical names, metadata digest and catalogue pin remain in the projection returned to the trusted host.

The corresponding BindingManager provider record is registered but is not observed healthy or qualified and is never transitioned to Enabled by the adapter. Projection does not create an application Binding, grant, invocation proof or executable provider. A normal V2 bind therefore cannot select the projected provider until an independent trusted lifecycle owner supplies qualification evidence and explicit enablement.

A newer catalogue generation gets new V2 capability/provider IDs. Old metadata records are not silently rewritten; old proofs fail their current-pin check.

Projection namespace V2 derives capability and provider IDs from the length-delimited tenant, app-router and service ID, with a distinct projection namespace and the existing generation suffix. Same-named services in independent app-routers can coexist without adopting another router's binding. Earlier unscoped projection records are not migrated or implicitly enabled; a trusted lifecycle owner must explicitly re-project/requalify intended bindings. Recreating a lab adapter from the same exact snapshots produces identical scoped IDs but does not retain grants, health or qualification.

### 5.4 Invocation and effect authority

For an invocation, the adapter checks tenant, app-router, caller, service, operation, payload bound, expiry, nonce and exact canonical policy revision against the current catalogue. It computes the payload digest over the exact input bytes and builds the canonical InvocationScope projection.

The destination effect boundary is independent of AMF Guard. The adapter requires it and checks it first, then delegates to canonical Guard. Missing effect authority or an effect denial does not consume the one-use AMF Guard nonce. Missing canonical Guard or a Guard denial fails closed.

The returned AmfAuthorizationProof is opaque and carries the exact catalogue pin, scope, effect and authorization time. It is not an executor and is not a reusable grant. revalidate_proof checks that the current catalogue generation, digest and policy revision still match and rechecks the effect boundary. Since the AMF nonce is one-use, revalidate_proof does not call Guard a second time; the downstream dispatcher must perform its own immediate destination authorization before any effect.

### 5.5 Workflow proposals

plan_workflow delegates to the canonical planner and validates the returned tenant, router, workflow identity/revision, complete topological step set and required write-approval set. The V2 proposal stores a private fingerprint of the exact source definition and the catalogue pin.

authorize_workflow_step requires the same unchanged proposal and definition, the current catalogue pin, the exact planned step, operation/effect match and exact-action approval for writes. It then follows the same Guard plus destination-effect authorization path. There is no V2 execute_plan method.

## 6. Zero Horizon and Terminal V4 integration contract

Zero Horizon hosts/consumes Mini Horizon V2; it does not own a second AMF Guard. Terminal V4's Ship-scoped Gateway at /v4/mcp remains its local connector and Ship-grant surface. The future upstream AMF provider slot must be namespaced, opt-in, tenant/Ship/pilot scoped and fail closed when the canonical V2 adapter is unavailable.

A local Terminal connector approval is not an AMF Guard grant. A Terminal workflow preview is not an AMF plan or execution permit. A Mini Horizon workflow plan is not permission to call a Terminal connector. The final dispatch must bind the verified account and exact current Ship membership, preserve existing Ship connector grant/approval checks, obtain canonical AMF Guard authorization, obtain destination effect authorization, and revalidate expiry/revocation immediately before the operation. Discovery must not leak credentials, vault secrets or cross-Ship descriptors.

No remote ANP route, live Gateway dispatch, production canonical port, live Auth, SSDB service or Zero-native execution is qualified by the adapter boundary tests.

## 7. Tests and remaining release gates

The V2 core suite passes 115 tests and strict Clippy. The canonical AMF workspace passes 356 tests, formatting and strict Clippy. The isolated pinned mh-amf wrapper passes 5 tests. The concrete canonical runtime passes 6 tests and strict Clippy, including exact Guard authorization/replay/revocation, durable catalogue projection, revision mismatch rejection, canonical workflow planning, V2 adapter wiring and missing-SSDB fail-closed behavior. The Terminal V4 arcum-control suite passes 77 tests; its strict Clippy run remains blocked by unrelated existing lints in libssdb, arcum-domain and arcum-store.

Required before production integration:
1. Open and qualify the real tenant SSDB Rack/table with the production connection file; test restart, storage outage, grant revocation, replay and catalogue/service update ordering.
2. Make canonical service/catalogue revisions advance consistently as one policy revision whenever any service, provider, operation or effect changes. The concrete reader currently fails closed if per-service revisions differ.
3. Inject the actual Arcum Shield/Zero destination effect boundary and Arcum Auth verified principal; no test allow-boundary is suitable for production.
4. Wire the concrete runtime into Zero Horizon's process lifecycle and Terminal V4 Gateway upstream slot with exact Ship/member scope and dispatch-time revalidation.
5. Qualify ANP/remote transport, Arcum Zero execution and provider lifecycle independently. Keep all unavailable paths fail-closed until those gates pass.

## 8. Source references

- Original Mini Horizon source: TEST11R/mini-horizon commit 8c6eac00625513edde083085932838b2d23b0104.
- Canonical AMF crates: TEST11R/arcum-amf commit a71d5aa57d01c752aba6074050e9cb1c13415643.
- V2 target: TEST11R/mini-horizon-v2, branch implementation/continuous-build.
- V2 implementation files: src/amf_adapter.rs, src/bindings.rs, src/lib.rs, tests/amf_adapter.rs.
- Original design note: docs/M14-MULTI-MCP.md in TEST11R/mini-horizon.

### Scoped projection upgrades

The v2 projection namespace derives each capability/provider ID from the
exact tenant, router and service. Existing unscoped IDs from earlier
builds are not equivalent to these scoped IDs. A previously enabled legacy
provider is neither migrated nor implicitly retired by projection.
Before serving an upgraded installation, the trusted deployment lifecycle
must explicitly retire any effective legacy binding and reconcile existing
client declarations and grants. A saved Enable preference is not current
qualification or evidence of an effective binding. Re-project through the
current canonical catalogue, then independently qualify and grant only the
new scoped IDs. Never infer the router of an old unscoped record.

The disposable regression seeds legacy enabled metadata and a separate
enabled router, projects only the intended router, checks that its new
provider remains unqualified, verifies the neighbor and legacy generation
are unchanged, and independently reconstructs the new scope with a fresh
manager. This proves catalogue/binding behavior only; it does not establish
an actual persistent archive restart or live upgrade qualification.

### Canonical store custody

The canonical runtime now opens the named enrolled table once and passes
the exact same canonical store handle to the existing Guard, durable service
registry and durable catalogue. This removes independent descriptor reopen
windows (which could otherwise bind these readers to different storage
identities). No grant, decision or storage result is cached, and no new
table or authority is provisioned. The descriptor must still be supplied
from a trusted installation location.

The new reconstruction test uses the canonical MemoryKvStore test double:
a consumed nonce remains consumed when all three components are recreated
against the same store, the catalogue digest stays unchanged, and a
missing grant or different router is refused. This is not a running SSDB
engine or physical restart proof.

Verification: 117 root Rust tests and nine canonical-runtime tests passed
under Rust 1.89, locked offline; strict Clippy for both passed. The core
legacy projection regression and canonical shared-store reconstruction test
run without live services or credentials. AI work, NOT RELEASE, not
independently reviewed by a human specialist.

### Native restart acceptance runner

`canonical-runtime/scripts/test-native-restart.sh` stages a private copy of
a digest-verified SSDB executable, creates a brand-new disposable database
and enrolls a dedicated test-only table. It executes the canonical runtime
in two distinct processes across a native engine stop/start: the first
seeds synthetic catalogue metadata and grants, consumes one nonce, revokes
another, and records the catalogue digest; the second requires the same
digest and refuses replay, revocation, missing grant and a different
router. No production data directory or descriptor is accepted by the
runner. The new Rust test is ignored by ordinary test runs.

The script passes shell syntax and incorrect-binary-digest refusal and
cleanup checks. The canonical runtime builds/tests with nine passing
ordinary tests, one ignored native test, and strict Clippy passing. This
does not claim that the two native phases ran. Actual acceptance requires
an authorized compatible SSDB executable and the pinned canonical AMF
source/dependency graph on the test host.

### Snapshot replacement race

A deterministic store test reproduced a service replacement between the
registry scan and exact record lookup: the old operation list was returned
under a new policy revision and metadata digest. The adapter now compares
the complete exact service spec from both observations, failing closed on a
mismatch. A fresh observation can read the complete replacement normally.
Ten canonical ordinary tests now pass (one native test ignored), strict
Clippy and the optimized build passed.

The native runner was also compiled on ERA, ARM64 Rust 1.89, with the exact
pinned canonical source and locked public crates. Two isolated engine
candidates opened the enrolled table but failed the first synthetic
service registration with a canonical storage error; no restart pass is
claimed. The runner now checks exact select, projection scan, compare-insert
and compare-delete separately to localize this failure without printing
backend diagnostic contents or descriptor secrets.

### Native enrollment compatibility verified on ERA

The failures were reproduced on ARM64 with a real, disposable SSDB instance.
The canonical page reader requests 64 records, while the default newly
enrolled descriptor reported records=4. After explicitly enrolling 64,
select and projection passed but the canonical random nonzero u64 row ID
collided with the default policy window 1..1000000. The canonical AMF store
requires a dedicated table whose enrolled row range covers its allocation
domain. The test runner now explicitly enrolls records=64 and
first_row=1, last_row=18446744073709551615 for that disposable table only.
This is not a change to any existing or production enrollment. Incompatible
real deployments must be requalified by their authority; no client grant or
existing policy may be silently expanded.

With the verified existing lab ARM64 SSDB executable SHA-256
ce5cd4d24075b15bf8ed31f5d31f8fbb276b654d89f3cbecfeb65867f7ab5174,
Rust 1.89 and exact pinned canonical AMF source a71d5aa, both
native acceptance phases passed on ERA. The separate processes across
actual engine stop/start verified the retained catalogue digest, one-use
grant replay rejection, revocation persistence, missing grant and wrong
router refusal. Exact compare-insert/read/delete prerequisites also passed.
Recorded result: AMF-DISPOSABLE-NATIVE-RESTART-PASS, seed 2.59 seconds,
check 1.11 seconds. No live DB, installed panel, production grant, protected
Zero-native mode or remote ANP was changed or qualified.
