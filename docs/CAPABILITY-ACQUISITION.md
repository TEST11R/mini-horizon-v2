# Mini Horizon V2 Capability Acquisition Workflow

**Owner:** Mini Horizon V2 platform
**Entry point:** A client app's declared capability requirement cannot be satisfied by an eligible compatible provider.

## 1. Trigger and immediate behavior

A capability gap is reported when a required capability is absent, no provider supports the requested contract range, or all candidates are ineligible because of qualification, health, platform, resource or policy constraints.

V2 must distinguish at least:

- missing_capability: no capability contract is registered;
- incompatible_contract: capability exists but the requested version range has no compatible contract;
- missing_provider: compatible contract exists, but no provider implements it;
- provider_unqualified: implementation exists but lacks required qualification;
- provider_unavailable: qualified provider is unhealthy, disabled or capacity-limited;
- authorization_denied: a provider may exist, but this app lacks the exact grant.

Only the first four are candidates for capability acquisition. authorization_denied is not a reason to create another capability or bypass policy. provider_unavailable is not automatically a capability gap.

A required feature remains blocked or the app remains degraded according to its manifest. No fallback may widen permissions, silently change semantics or route to an unapproved provider.

## 2. Proposal contract

A proposal must be authenticated to the requesting app/publisher and contain:

- the problem and reusable use case;
- requested capability operations and version constraints;
- typed input/output and error contracts;
- effect classification (read, write, delete, network, external side effect, etc.);
- data and tenant/resource scope;
- requested permissions and approval owner;
- dependencies, platform/architecture constraints and resource/time bounds;
- expected health/readiness, cancellation and failure behavior;
- test vectors, negative cases and compatibility expectations.

Do not accept executable provider bytes as an approved implementation merely because they are attached to a proposal. Treat all app/publisher-submitted code as untrusted.

## 3. Platform-owned acquisition lifecycle

1. Intake: authenticate the publisher and validate proposal bounds and schema.
2. Classify: decide whether the requested ability is common infrastructure, a reusable capability, a mixed feature, or app-specific product behavior. Reject attempts to move app business logic into V2 without a reusable platform reason.
3. Deduplicate: compare capability semantics, not just display names. Reuse an existing compatible contract where possible.
4. Specify: assign/confirm a stable capability ID; freeze operation schemas, effects, permissions, dependencies, compatibility policy and resource limits.
5. Implement: build one or more compatible providers in the V2 ecosystem. Keep provider code out of every consuming app.
6. Verify: run contract, compatibility, security, tenant-isolation, lifecycle, crash, quota, revocation, negative and regression tests.
7. Qualify: record immutable build/test/provenance evidence and publisher signature. Unqualified providers remain unavailable to production apps.
8. Register: add capability/provider descriptors with revision checks. Registry presence is metadata, not activation, qualification or authority.
9. Enable: a trusted V2 operator/policy enables the exact provider generation for an eligible environment.
10. Authorize and bind: canonical authority grants the requesting app/tenant only the required operations and resource scope; the resolver creates scoped bindings.
11. Observe: report readiness, version, qualification and health separately. Audit proposal, approval, release, grant, use and revocation.

No automatic self-approval or self-grant. A proposal must never turn an app registration into permission to install or execute code.

## 4. Reuse and compatibility

One provider may satisfy multiple applications. Each consumer keeps separate identity, configuration, credentials, grants, data, tasks, events, results, quotas and audit scope.

When a new contract version is introduced, preserve older compatible versions while consumers still depend on them. Breaking changes require a new major contract version, migration evidence and an explicit consumer cutover. A provider may implement multiple contract versions during migration.

A consuming app should not need a rebuild merely because a compatible provider implementation is replaced. It may need a manifest update when it changes its declared contract requirements or requests a new capability.

## 5. Current code status

The existing V2 code has local capability/provider registries, manifest requirement planning, compatibility selection and scoped operation binding. The full durable proposal intake, governance/review, contract publication, provider build pipeline, signed qualification evidence, controlled activation and consumer notification flow are not yet implemented as one end-to-end workflow. This document defines the required lifecycle; it is not evidence that the workflow is available in a running service.
