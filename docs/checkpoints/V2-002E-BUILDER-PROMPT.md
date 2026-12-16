# Builder Checkpoint — Mini Horizon V2 Extensibility-First Contract Freeze

**Repository:** https://github.com/TEST11R/mini-horizon-v2  
**Branch:** main  
**Checkpoint:** V2-002E — Extensibility Contract and Core-Independent Component Addition  
**Mode:** architecture/contracts only; do not begin runtime implementation in this checkpoint.  
**Authority:** repository source and committed specifications. Do not assume features are implemented because they are described.

## Objective

Freeze the contracts that make Mini Horizon V2 extensible: a future compatible component must be addable, discoverable, validated, installed, registered, enabled, upgraded, replaced, disabled, revoked and removed without editing or recompiling Mini Horizon core source.

This is a mandatory architecture requirement, not a future optional enhancement.

## First actions

1. Inspect the complete V2 repository and current branch/history.
2. Read README, ARCHITECTURE, CAPABILITY-MODEL, APPLICATION-BOOTSTRAP, EXECUTION-MODEL, SECURITY-MODEL, MIGRATION-MAP, ROADMAP and EXTENSIBILITY-CONTRACT.
3. Compare the V2 documents with original Mini Horizon only where needed to understand existing contracts. Do not copy the original workspace wholesale.
4. Report contradictions, missing decisions and duplicated authority before changing files.
5. Preserve all existing commits and user work. Do not reset, force-push, rewrite history or overwrite files without fetching their current contents and blob SHAs.

## Required design outputs

Produce reviewable, mutually consistent specifications/ADRs for:

- stable ID and naming rules;
- capability descriptor and operation schema;
- provider descriptor and execution class;
- package manifest, artifact digest, signature and publisher trust;
- app manifest and requested capability constraints;
- binding, grant, lease and tenant scoping;
- provider identity and authenticated IPC;
- async task envelope, event stream, result and cancellation;
- lifecycle state machines and generation fencing;
- dependency graph, semantic-version compatibility and deterministic resolution;
- install/stage/activate/upgrade/rollback/revoke/uninstall;
- error taxonomy and fail-closed behavior;
- serialized wire contracts versus internal Rust traits;
- audit/provenance/evidence and qualification state.

Clearly mark every unresolved choice. Do not silently select an implementation technology where the architecture has not approved it.

## Non-negotiable invariants

1. Capability != provider != package != installation != binding != grant.
2. Discovery, registration, installation, enablement, health, qualification, availability and authorization are separate states.
3. A manifest can request authority but never grant it.
4. A provider cannot self-assign permissions, tenant identity or qualification.
5. Core exposes stable versioned contracts; no internal Rust trait object is a cross-process ABI.
6. Third-party extensions run isolated by default; no arbitrary native plugin loading in the trusted core.
7. Package signatures establish integrity/publisher provenance, not safety or permission.
8. All extension operations are authenticated, bounded, audited and fail closed.
9. Dependency resolution never executes provider code or expands authority.
10. A compatible new extension must not require a core source change or core rebuild.
11. App/tenant data, tasks, events, secrets and results are isolated.
12. Remote providers stay closed until ANP and multi-host gates pass.
13. SSDB, Auth, AMF, ZERO and ANP remain independently qualified dependencies; do not invent replacement authority.
14. Do not claim production readiness based on documentation or unit tests alone.

## Required acceptance criteria for the design checkpoint

- The docs define one coherent extension package and provider model.
- The docs define the install/verify/stage/activate/lifecycle pipeline.
- The docs define compatibility, dependency and rollback semantics.
- The docs define isolation and authority boundaries for native, isolated and remote providers.
- The docs define the acceptance test matrix for adding a sample provider without a core rebuild.
- README and ROADMAP link to the new requirement and accurately label it as designed, not implemented.
- Every change is committed with a focused commit message and the commit SHA recorded.
- Fetch the committed files from GitHub after writing and verify their contents.
- Run link/reference consistency checks and report any remaining contradictions.

## Explicitly do not do

- Do not start implementing registry, plugin loader, provider host or scheduler in this checkpoint.
- Do not run arbitrary extension code on the host.
- Do not introduce a new database, transport, identity or policy authority.
- Do not weaken fail-closed behavior to make a demo pass.
- Do not mark V2-002, V2-003 or any implementation milestone complete merely because documents exist.
- Do not delete, squash or rewrite prior history.
- Do not report tests as passed unless they were actually executed and their output is retained.

## Required final report

Return:
1. exact files read and changed;
2. architecture decisions frozen;
3. unresolved decisions and why they remain open;
4. acceptance matrix and test plan;
5. commit SHAs and post-commit verification;
6. exact next checkpoint recommendation.

Stop at the design checkpoint. Wait for review before implementation.
