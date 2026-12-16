# Extensibility Contract — Add Components Without Core Changes

**Status:** mandatory V2 design requirement; implementation not yet present.
**Applies to:** capabilities, providers, adapters, application integrations and future device/cloud components.

## 1. Normative requirement

Mini Horizon V2 MUST allow a new compatible component to be installed, discovered, validated, registered, enabled, upgraded, disabled, replaced and removed without editing or recompiling the Mini Horizon core.

This requirement applies to independently packaged extensions. It does not mean arbitrary code may be loaded into the trusted process. Every extension must enter through a documented, versioned extension contract and an approved provider execution class.

A component that requires a core change is not an independent extension. Such a change must be justified as a core API/contract evolution, versioned, reviewed and tested for backward compatibility.

## 2. Extension model

Keep these identities separate:

- **Capability:** stable, versioned statement of an ability and its operations.
- **Provider:** implementation of one or more capabilities.
- **Package/artifact:** installable, content-addressed deliverable containing provider code and metadata.
- **Binding:** app- and tenant-scoped connection to a selected provider under an authorization grant.
- **Grant:** authority issued by the canonical policy authority; never self-issued by a package or provider.
- **Installation:** presence of a verified artifact on a runtime node; installation alone does not register, enable, qualify or authorize it.

A package may provide multiple capabilities. A capability may have multiple competing providers. Apps depend on capability contracts, not provider-specific implementation details unless they explicitly declare a provider constraint.

## 3. Extension package manifest

The exact wire schema is a V2-002 deliverable. The logical manifest MUST include:

- schema version and package format version;
- globally unique package ID, package version and publisher identity;
- package digest and signature envelope;
- one or more capability IDs and supported contract-version ranges;
- provider ID, provider version and execution class;
- entrypoint or service endpoint declaration (never an arbitrary host command);
- dependency IDs, version constraints and optional/required status;
- supported OS/architecture/runtime versions;
- configuration schema and secret-reference declarations;
- requested permissions/effect classes (requests only, not grants);
- CPU, memory, storage, concurrency, payload and timeout limits;
- health/readiness, drain, shutdown and upgrade protocol;
- provenance, SBOM/reference and qualification evidence references;
- rollback compatibility and data migration declarations.

Manifests must be strictly parsed, bounded in size/depth, reject unknown critical fields, and be canonicalized before digest/signature verification. No secret values belong in manifests.

## 4. Provider execution classes

1. **Built-in/native:** compiled into the trusted runtime distribution. Changes require a core release and review. Not dynamically loaded from third parties.
2. **Isolated local:** separately installed process/container with narrow authenticated IPC, OS-enforced resource limits, restricted filesystem/network access and explicit lifecycle supervision. This is the default for third-party extensions.
3. **Remote:** separately addressed service reached only through an authenticated, policy-controlled transport. Remote execution remains closed until the relevant ANP and multi-host gates pass.

A container label alone is not proof of isolation. The implementation must test the actual OS boundary and threat model. WASM may be evaluated as a future sandbox class, but must not be assumed secure without a defined host ABI, capability restrictions and adversarial tests.

## 5. Install and activation pipeline

The runtime MUST implement this ordered pipeline:

1. Receive package from an approved source or local operator.
2. Enforce archive size, file count, path traversal and decompression limits.
3. Verify publisher trust, signature, digest and revocation status.
4. Validate manifest schema, package identity and compatibility.
5. Resolve dependencies without executing extension code.
6. Evaluate policy and operator approval requirements.
7. Stage artifact in a content-addressed, immutable location.
8. Create isolated provider configuration and scoped secret references.
9. Start provider under least privilege and resource limits.
10. Authenticate provider identity and perform protocol handshake.
11. Run health/readiness and contract conformance checks.
12. Register provider and its capability offerings.
13. Enable only after qualification policy and operator/policy approval.
14. Create app bindings only after separate authorization grants.
15. Record append-only audit events and produce an installation report.

Failure at any step must leave the component disabled and must not create app authority. Staging must be cleaned safely or retained quarantined for inspection.

## 6. Lifecycle and replacement

Required lifecycle operations: inspect, install, validate, stage, register, enable, health-check, drain, disable, upgrade, rollback, revoke, uninstall and remove.

- Operations must be idempotent and generation-fenced.
- Upgrade must verify compatibility and signatures, stage a new version, run checks, shift eligible bindings, drain the old generation and preserve rollback evidence.
- Breaking capability-contract changes require a new major contract version.
- Provider replacement must not silently change an app's requested contract or widen its grants.
- Uninstall must refuse or explicitly resolve active bindings, tasks, leases and data ownership.
- Revocation stops new work immediately; in-flight task treatment must follow explicit effect-specific policy.
- Rollback must not restore revoked credentials, grants or compromised artifacts.

## 7. Dependency and compatibility rules

- Use semantic versioning for package and contract versions, with distinct version namespaces.
- Declare inclusive/exclusive ranges unambiguously.
- Resolver output must be deterministic and explain selected and rejected candidates.
- Detect cycles, missing dependencies, incompatible ranges, singleton conflicts and unsatisfied platform constraints.
- Optional dependencies must be explicit and surfaced as degraded features when absent.
- Do not execute provider code during dependency resolution.
- Do not automatically upgrade a provider across a breaking contract boundary.
- A provider may be enabled while still unqualified; production binding policy must reject it unless the deployment explicitly permits that evidence level.

## 8. Security invariants

- Package signature proves publisher/artifact integrity, not safety or permission.
- Registry presence is not authorization.
- Installation is not enablement.
- Health is not qualification.
- Qualification is not an app grant.
- App manifest requests are not grants.
- Provider identity is not tenant identity.
- A provider cannot grant itself permissions or alter its trust level.
- A package cannot choose arbitrary host paths, sockets, commands or secrets.
- Provider-to-runtime calls are authenticated, bounded, versioned and audited.
- Tenant context is derived from authenticated runtime bindings, never trusted from provider-supplied fields.
- Secrets are referenced through a secret broker and are not exposed in logs, manifests or audit payloads.
- Default-deny filesystem, process, network and device access for isolated providers.
- Remote providers and effects remain unavailable until transport and authority gates are independently qualified.
- Untrusted extensions must never run as native code inside the trusted core process.

## 9. Core API stability and extension points

The core exposes a small, versioned set of contracts:
- package/manifest validation;
- capability and provider descriptors;
- provider lifecycle control;
- authenticated provider IPC protocol;
- capability invocation and task/event interfaces;
- health/readiness and diagnostics;
- configuration and secret references;
- audit and policy decision integration.

Internal Rust structs, crate paths and trait objects are not a cross-process ABI. Wire schemas must be independently versioned and support compatibility negotiation. Extension-specific fields must use a documented namespaced extension mechanism; critical security semantics cannot be hidden in unknown extension fields.

## 10. Required acceptance tests

The extension system is not complete until tests demonstrate:

1. Add a new isolated provider package without changing core source or rebuilding core.
2. Discover and validate a compatible provider through its manifest.
3. Reject tampered artifact, invalid signature, revoked publisher and digest mismatch.
4. Reject malformed, oversized, path-traversal and decompression-bomb packages safely.
5. Reject incompatible runtime/API/contract versions and missing dependencies.
6. Detect dependency cycles and conflicting singleton providers deterministically.
7. Keep installed/registered/healthy providers disabled until explicit enablement.
8. Prevent an app from invoking a capability without a valid scoped grant.
9. Prove app A cannot read app B's bindings, tasks, events, secrets or results.
10. Enforce process, memory, CPU, storage, network and concurrency limits.
11. Survive provider crash, timeout, restart, drain and cancellation without authority leakage.
12. Upgrade and rollback while preserving contract compatibility and audit history.
13. Revoke a provider/publisher and block new work; verify in-flight effect policy.
14. Uninstall safely when bindings or tasks remain.
15. Confirm no core source diff is needed to add a test extension.
16. Run adversarial tests against IPC parsing, confused-deputy paths and tenant-context spoofing.

A passing unit test suite alone is insufficient; include integration and adversarial evidence for the supported isolation class.

## 11. Out of scope for the first extension milestone

- Arbitrary native dynamic-library loading.
- Unreviewed automatic downloads and silent auto-enable.
- Extensions modifying core policy or granting themselves authority.
- Automatic execution of install scripts with host privileges.
- Production remote extensions before ANP qualification.
- Claiming a sandbox boundary solely because a package runs in a container.

## 12. Definition of done

The first extension milestone is complete when a separately packaged sample provider can be installed, signature-verified, compatibility-checked, isolated, registered, enabled, bound to a test app under a test grant, invoked asynchronously, observed, drained, upgraded, rolled back, revoked and removed — all without changing or rebuilding the core — and all required acceptance tests pass.

Until then, this document is a normative design requirement, not an implementation claim.
