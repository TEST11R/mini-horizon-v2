# Builder Directive — Mini Horizon V2 Continuous Implementation Builds

**Repository:** https://github.com/TEST11R/mini-horizon-v2  
**Branch:** main (or a dedicated implementation branch created from current main; never rewrite main history)  
**Mode:** continuous, incremental implementation and verification  
**Starting point:** latest repository HEAD, including the corrected client/native-host/remote-workforce architecture.

## Mission

Turn the V2 architecture into a working, tested runtime through successive small builds. Do not stop after producing more design documents. Each increment must compile, pass relevant tests, be committed, and leave a reproducible state before the next increment.

Do not wait for the user to say “continue” after every successful increment. Continue automatically while the next step is clear, safe and within the approved architecture. Stop only for a genuine unresolved security/authority decision, missing external dependency or credential, or a failure that cannot responsibly be resolved.

Do not claim implementation, tests, CI or security properties without actually producing evidence.

## First action: repository audit

1. Fetch latest main and inspect history. Preserve every existing commit and user change.
2. Read README, ROADMAP, ARCHITECTURE, APPLICATION-BOOTSTRAP, CAPABILITY-MODEL, EXECUTION-MODEL, SECURITY-MODEL, WORKFORCE-INTEGRATION, EXTENSIBILITY-CONTRACT and MIGRATION-MAP.
3. Treat the corrected architecture below as canonical. Resolve conflicting old wording in a focused documentation commit.
4. Inspect the actual tree for source, toolchain, tests and CI. Do not assume the repository is empty or implemented.
5. Record HEAD SHA, tree, toolchain, tests/CI, unresolved decisions and first build slice in a build checkpoint.

## Canonical architecture — non-negotiable

### Application clients
- Mini Horizon is the shared runtime/platform.
- Terminal V4 is an application client of the current Mini Horizon instance. It is not a worker.
- Mini Horizon has an Application Client Catalogue containing authenticated app identity, publisher/provenance, manifest/version, requested capabilities, lifecycle, deployment generation, scoped bindings and readiness.
- App registration and catalogue visibility are not authorization. A manifest requests capabilities; it never grants them.
- This catalogue is separate from the capability/provider catalogue and remote workforce projection.

### Capabilities and providers
- Apps declare versioned capability contracts and operations, not hard-coded implementations by default.
- Mini Horizon resolves requirements to compatible eligible providers and creates app/tenant-scoped bindings under canonical authorization.
- Keep client, capability, provider, package, installation, binding, grant and task as separate identities.
- Providers may be shared, but app data, secrets, tasks, events and results remain isolated.
- Third-party providers run isolated by default; never load arbitrary third-party native code into trusted core.

### Native host execution is the default
- Mini Horizon's own host is the built-in default execution target through the Host Execution Provider.
- The host is not a worker instance and must not be inserted into a worker/workforce catalogue.
- Account for actual CPU, RAM, storage, concurrency, installed capabilities and host health.
- Native execution uses local resource reservations and task-attempt fencing. It requires no Arcum Horizon workforce lease.
- Native execution still requires authenticated app identity, valid binding/grant, capability and operation eligibility, health/qualification, quotas, resource limits, effect policy and destination authorization.
- Prefer the native host when policy permits and it can satisfy the task.

### Remote workforce is optional federation
- Arcum Horizon-assigned remote workers are additional capacity, not Mini Horizon's default execution target.
- Only external worker instances belong in the remote workforce projection.
- Remote execution requires a verified exact tenant/zone/worker assignment and a current authenticated, fresh, unexpired and unrevoked Horizon workforce lease.
- A separate Mini Horizon task execution lease reserves a remote worker for one attempt and cannot outlive workforce lease validity.
- Never confuse native reservations, remote task leases and Horizon workforce leases.
- Remote fallback is prohibited when app policy, grants, data residency, effect, cost or destination rules prohibit it. Keep remote execution closed until Auth/AMF/ANP and multi-host gates are qualified.

## Close minimum contracts before implementation

The repository currently labels important design gates open. Do not skip them or pretend they are frozen. Close the minimum contracts needed for the first vertical slice and record concise ADRs:

1. Stable IDs, canonical serialization and version negotiation.
2. Application client identity, registration, manifest validation and lifecycle.
3. Capability/provider descriptors and provider identity.
4. App/tenant binding and grant-check interface.
5. Native Host Execution Provider and host resource accounting.
6. Async task envelope, states, events, results and cancellation.
7. Local reservation, attempt generation and stale-completion fencing.
8. Error taxonomy, fail-closed behavior and audit events.

Mark decisions frozen, provisional or blocked. Do not invent replacement identity, policy, transport or persistence authorities. Auth and AMF remain canonical authority dependencies. SSDB GRID remains the intended persistence dependency once its actual interface and qualification are available. Use explicit test doubles until integrations are ready.

## Continuous build sequence

### Build 0 — reproducible foundation
- Establish source workspace and toolchain through an explicit ADR.
- Prefer a small modular Rust core if consistent with existing constraints; do not create a large crate forest prematurely.
- Add formatting, linting, unit/integration tests and release-build commands.
- Add CI on every push and pull request: formatting, lint/Clippy, tests and release build.
- Pin/document toolchain and dependency policy. Produce a clean baseline build.

### Build 1 — contracts and in-memory registries
- Implement typed, versioned client, capability and provider descriptors.
- Implement deterministic in-memory registries with validation and revisions.
- Keep app clients separate from provider records and remote worker records.
- Test malformed descriptors, duplicate IDs, incompatible versions, stale revisions and tenant boundaries.

### Build 2 — Application Client Catalogue and bootstrap
- Implement app registration, authenticated principal interface, manifest validation and lifecycle.
- Implement required/optional capability declarations and deterministic resolution plans.
- Return explicit outcomes and rejection reasons.
- Never mark an app READY until required bindings pass every gate.
- Add Terminal V4-shaped fixture manifests without hardcoding Terminal-specific behavior into core.

### Build 3 — provider lifecycle and scoped bindings
- Implement provider registration, validation, enable/disable, health, drain and generation-fenced replacement.
- Implement app/tenant-scoped capability handles and authorization interface.
- Test policy authority with a fake only; production mode must fail closed if canonical authorization is unavailable.
- Prove two apps can share a provider without seeing each other's state.

### Build 4 — native host execution and async task engine
- Implement Host Execution Provider as the first/default execution target, never as a worker-catalogue record.
- Read actual host limits/capacity where supported; represent unknown values as unknown.
- Implement submit, observe, progress, result, cancel, deadlines, quotas, idempotency and attempt fencing.
- Test capacity admission/saturation, cancellation races, duplicate submission, stale completion, app isolation and restart behavior for the selected persistence mode.
- Never execute arbitrary shell commands or untrusted app code as a shortcut.

### Build 5 — isolated provider host and package lifecycle
- Implement separately packaged provider path.
- Verify signatures/digests and compatibility before activation.
- Use least-privilege process isolation and explicit IPC. A container label alone is not proof of isolation.
- Test provider crash, malformed IPC, resource limits, upgrade, rollback, revocation and uninstall.
- Prove a sample provider can be added without changing or rebuilding core source.

### Build 6 — durable state and recovery
- Integrate SSDB GRID only through its canonical reviewed interface and after verifying actual engine/API status.
- Do not silently substitute SQLite, Redis, PostgreSQL or another permanent database.
- Until SSDB is qualified, label test/in-memory mode clearly and do not claim durable recovery.
- Test crash recovery, torn writes, replay, orphan reservations, idempotency and stale generations.

### Build 7 — remote workforce adapter (gated)
- Start only after real Arcum Horizon, Auth, AMF and ANP contracts are available and reviewed.
- Remote workers remain unavailable by default until assignment verification, workforce lease validation, transport identity, destination authorization and multi-host qualification pass.
- Test expiry, revocation, wrong tenant/zone/worker, stale generation, disconnected-but-expired worker and prohibited fallback.

### Build 8 — Terminal V4 pilot
- Integrate Terminal V4 as the first real app client through the public client SDK/API.
- Terminal V4 discovers and requests capabilities through Mini Horizon; product-specific behavior stays in Terminal.
- Prove registration, scoped bindings, native host task execution, events/results, revocation and clean shutdown.
- Expand to other app clients only after this pilot passes.

## Every build increment must

1. State objective and acceptance criteria before editing.
2. Make the smallest coherent implementation slice.
3. Run formatting, lint/Clippy, relevant tests and release build.
4. Add regression tests for every defect found.
5. Inspect diffs for accidental changes, secrets, unsafe defaults and architecture drift.
6. Update docs/roadmap only to match verified implementation.
7. Commit with a focused message. Never rewrite history, force-push, reset user work or commit secrets/artifacts.
8. Fetch committed files/commit and verify the result.
9. Record commit SHA, exact commands, pass/fail counts, skipped tests, warnings and limitations in docs/build-log/.
10. Continue automatically to the next build when all gates pass.

If a build fails, diagnose and fix it before advancing. Never suppress tests, weaken security checks or change contracts just to get green. If blocked, preserve evidence, state the precise blocker and continue independent safe work.

## CI and release discipline
- CI must build the actual checked-out commit.
- Do not claim CI is enabled until workflow exists and a real run succeeds.
- Do not publish releases or deploy production without explicit approval.
- Keep artifacts/logs free of credentials, keys, bearer tokens and user data.
- Use lockfiles and reproducible build instructions.
- Minimize Rust unsafe code; justify and review every unsafe boundary.
- A green build is necessary, not sufficient, for security qualification.

## Do not
- Stop after another documentation-only checkpoint.
- Implement the whole roadmap in one unreviewable patch.
- Copy the original Mini Horizon workspace wholesale.
- Make Terminal V4 a special case in core.
- Model Mini Horizon as a worker or add it to its own workforce catalogue.
- Require a Horizon workforce lease for native execution.
- Treat registration, provider health, catalogue visibility or a connected socket as authorization.
- Invent SSDB/Auth/AMF/ANP APIs or claim their gates passed.
- Add remote execution just to make a demo look distributed.
- Report hypothetical test output as real evidence.

## Ongoing builder report
After every successful build, record checkpoint number, objective, files changed, decisions closed/open, exact commands and outcomes, CI URL/status, commit SHA, limitations and next build. At session end report verified state and resume next time from the last clean commit.

V2 is complete only after applicable acceptance gates, Terminal V4 pilot and independent security/integration review. Do not declare completion merely because the sequence was attempted.

## Start now
Start with Build 0's repository audit and reproducible foundation while closing the minimum contracts above. Do not ask the user to repeat the architecture. Do not stop after reporting a plan: perform the next safe implementation step, test it, commit it and continue.


## Mandatory universal capability-first platform direction

Before further implementation, read [Universal Capability-First Platform Directive](../UNIVERSAL-CAPABILITY-FIRST-PLATFORM-DIRECTIVE.md). This is a product-level instruction, not optional guidance.

Build reusable abilities once in Mini Horizon V2 as versioned capabilities/providers. Terminal V4 is the first application client and pilot, not the centre of V2. R2D2, Sellxbuy and future authorized apps must be able to consume the same platform abilities. Keep applications thin: they declare requirements and use authorized typed bindings; V2 owns shared registry/resolution, compatibility, provider lifecycle, grants, scheduling/execution, persistence/recovery and audit. Keep app-specific domain logic and UX in each app.

Before each feature, classify it as reusable platform capability, app-specific behavior or a split feature. Do not implement a reusable ability as a Terminal-only feature. Prove provider reuse across at least two independently scoped fixture applications while preserving data, credentials, tasks, events, results and grants isolation. Prove independent provider installation/replacement/upgrade/removal without rebuilding V2 core or clients; package parsing alone is insufficient.

**Execution mandate:** continue from the current implementation/continuous-build head after reading this directive and the handoff. Implement actual source code in small increments; do not stop at documentation or plans. Close the open ROADMAP gates in dependency order, including frozen contracts, signed registry/revisions/tenancy, provider lifecycle and real isolated activation, app-scoped bindings/grants, dependency resolution, signed app manifest/bootstrap and public SDK, async execution, SSDB-backed durable recovery, canonical Auth/AMF integration, installer/release/operations and the real Terminal V4 pilot. Remote workforce remains gated until its actual dependencies qualify. Preserve concurrent work; no force pushes, resets, security bypasses or production deployment without approval.

For every increment: state acceptance criteria, implement, add regression tests, run format/lint/tests/release build, inspect diffs, commit, fetch and verify, then record exact evidence and limitations. Continue automatically when safe. A green unit suite does not close a live integration, isolation, durability, deployment or production gate.


## Mandatory Client App Template ownership and continuation

The common Client App Template belongs inside this Mini Horizon V2 repository at templates/client-app/, with its generator in tools/create_client_app.py. Read the Client App Template and Capability Acquisition documents. The template is the reusable starter body for new client applications; every generated app has independent identity, manifest, data, configuration, UX and lifecycle.

Terminal V4 is the first real client used to validate template sufficiency. It does not own, fork or define the template. Do not copy Terminal product logic into the template or make V2 core depend on Terminal. Future clients such as R2D2 and Sellxbuy must be able to generate independently from the same V2 template.

The current generator and scaffold are an initial implementation slice only. Continue with the missing V2 code: stable typed capability invocation, a qualified app-facing transport/embedding boundary, authenticated and durable capability-gap proposals, review/deduplication, contract publication, provider qualification/activation, app-scoped authorization and gap-resolution notifications. Preserve fail-closed behavior; do not turn a missing capability into automatic provider installation or a grant. Add cross-app tests and generated-app compile checks to CI.


## Mandatory multi-runtime Client App Template and pre-auth bootstrap

The V2-owned Client App Template now generates Rust or Python clients from the same language-neutral app manifest and non-secret client.config.toml. The generator accepts --runtime rust|python and --app-id. Existing enrolled apps must preserve their verified stable app ID; never rotate identity merely to regenerate a scaffold.

For a new or existing Python 3.12 app, generate a Python reference project in a temporary sibling directory. Do not rewrite a Python app such as Terminal V4 into Rust. The template's pre-auth loader supports API/service origins, distinct Operations and Administration origins, separate tenant/platform realms and principal namespaces, OIDC issuer/client/resource audience/callback/scopes, local-account fallback, secret references, separate session and state cookies, bounded state TTL, nonce, S256 PKCE and ARCUM-compatible environment aliases.

Configuration is read server-side before login and is not an anonymous browser authority document. It contains no password, client-secret value, bearer token or signing key. Production requires HTTPS and Secure/HttpOnly/SameSite cookies; local-development login is loopback-only. Tenant authority comes from authenticated server-side subject binding to immutable issuer+sub; pre-auth tenant hints never establish authority. Platform Administration uses its own identity authority and session cookie.

The Python starter still does not include a qualified V2 client transport. Continue that as a separate V2 platform gate and do not fake provider invocations or invent an undocumented transport. Existing apps should migrate only their common bootstrap/config shell and retain their product routes, data, auth semantics, modules and lifecycle.
