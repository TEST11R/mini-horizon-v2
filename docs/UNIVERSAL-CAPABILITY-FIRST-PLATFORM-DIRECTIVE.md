# Universal Capability-First Platform Directive

**Status:** Mandatory product and implementation direction  
**Applies to:** Mini Horizon V2 and every current or future application built on it  
**First application pilot:** Arcum Terminal V4  
**Other intended clients:** R2D2, Sellxbuy and future authorized applications

## Core principle

**Build the ability once in the Mini Horizon ecosystem. Make it compatible. Allow every authorized application to use it.**

Mini Horizon V2 is the shared application runtime and capability platform. Terminal V4 is its first application client and validation pilot; V2 must not be designed around Terminal or contain Terminal-specific assumptions. R2D2, Sellxbuy and future applications must be able to consume the same compatible platform capabilities through the same public contracts.

## 1. Thin application clients

An application declares the capability IDs, contract versions and operations it requires. It does not select or hard-code a provider implementation unless an explicit policy or product requirement demands a pinned choice.

Mini Horizon is responsible for:
- application identity, manifest validation and lifecycle;
- capability and provider contracts, registry and version compatibility;
- dependency resolution and provider qualification/availability;
- canonical authorization, grants, tenant/application-scoped bindings;
- provider installation, activation, health, replacement, upgrade, disable and revocation;
- native execution, task lifecycle, events, results, quotas and resource accounting;
- persistence, recovery, audit and extension/package management.

Applications retain their own product logic, domain model, UX and genuinely app-specific workflows. Their SDK/API surface should make requesting and using an approved capability straightforward. Do not duplicate the platform's resolver, registry, lifecycle, scheduler or authority system inside an application.

## 2. Reusable ability decision

Before implementing any feature, classify it:

1. **Reusable platform ability:** implement it as a versioned capability contract and provider in Mini Horizon V2. Do not build a Terminal-only copy.
2. **Application-specific behavior:** implement it in that application, using platform capabilities where appropriate.
3. **Mixed feature:** keep reusable execution/infrastructure in V2 and the product-specific orchestration, data model and UI in the application.

A capability is reusable when two or more applications could reasonably consume it, or when it is a foundational runtime, security, storage, communications, scheduling, monitoring or execution ability.

## 3. Compatibility and independent lifecycle

A compatible provider/component must be installable, replaceable, upgradeable, disableable, revocable and removable independently, without rebuilding Mini Horizon core or every application. Provider contracts must be versioned and validated. Third-party providers remain isolated by default; never load arbitrary third-party code into trusted core.

Do not claim independent extensibility based only on parsing a package or storing provider metadata. Prove actual package verification, compatibility checks, activation, health, isolation, replacement/rollback and uninstall behavior.

## 4. Shared providers, isolated applications

One eligible provider may serve multiple authorized applications. Sharing implementation does not share authority or data. Keep application/tenant identity, credentials, configuration, tasks, events, results, quotas, grants and audit scopes isolated. Prove this with at least two independently enrolled fixture applications, not only a Terminal-shaped test.

Discovery or a connected socket is not authorization. A manifest requests; canonical authority decides. Every operation must use the correct app/tenant binding and operation-specific grant. Fail closed if authority or required qualification is unavailable.

## 5. SDK and developer experience

Publish a stable, typed, versioned application SDK/API. The normal app workflow should be:
1. declare required and optional capabilities and acceptable versions;
2. register/authenticate the application;
3. ask V2 to resolve compatibility and dependencies;
4. obtain only authorized scoped bindings;
5. invoke typed operations and observe task events/results;
6. handle unavailable, revoked, incompatible and degraded capabilities explicitly.

The SDK must not bypass authority, expose provider secrets, or turn a capability request into an automatic grant.

## 6. Implementation and verification rule

Do not stop at architectural documents, plans, mock adapters or isolated unit tests. Implement the actual code in small reviewable increments, add regression and cross-application tests, run formatting/lint/tests/release builds, inspect the diff, commit, fetch and verify each increment, and update the roadmap/checkpoint with exact evidence.

Keep all existing architecture and safety gates:
- Auth and AMF remain canonical authority dependencies.
- SSDB GRID remains the intended canonical persistence dependency; do not silently substitute another permanent database.
- Arcum Horizon remote workforce is optional and remains gated by its real contracts and qualification.
- Mini Horizon's native host is the default execution target and is not a workforce worker.
- Do not deploy, alter live services, or publish production releases without the required approval.

## 7. V2 completion means a platform, not a Terminal demo

The platform is not complete merely because Terminal can connect. Completion requires the applicable contract, registry, provider lifecycle, binding/grant, dependency resolution, SDK/bootstrap, execution, durable recovery, isolation, integration, installer/release and operations acceptance gates. Terminal V4 is the first real pilot; other app clients must be able to reuse the same platform contracts without a V2 core rewrite.

Every status report must separate implemented, locally tested, independently qualified, integrated, deployed and production-accepted states. Never turn a passing focused test into a claim that a whole milestone is complete.


## 8. One V2-owned Client App Template

The reusable common application body is maintained in Mini Horizon V2 under templates/client-app/ and generated by tools/create_client_app.py. Every new app starts from this V2-owned template and receives its own identity, publisher, manifest, configuration, app data, product UX and lifecycle. Do not move the template into Terminal V4 or make V2 depend on Terminal-specific behavior.

The template provides common client structure and the supported V2 SDK boundary; it is not a privileged universal app and does not own provider registration, permission grants or arbitrary execution. Terminal V4 is the first real app client used to validate the template, while R2D2, Sellxbuy and future apps must be able to use it independently.

When a reusable ability is missing, the app reports a capability gap and submits a proposal to V2. V2 owns deduplication, contract definition, provider implementation, compatibility/security qualification, registration and release. Registration does not grant access: canonical authority separately authorizes each app/tenant and exact operation. Never let an app self-approve, self-register executable code or fork a reusable provider privately. See Client App Template and Capability Acquisition documentation.

The first template slice currently supports compatibility planning and scoped operation binding through the in-process LocalClient API. It does not yet provide a network client protocol, general typed invocation for arbitrary operations, or the durable end-to-end capability-proposal workflow. Keep those as explicit V2 implementation gates until code and tests prove otherwise.


## 9. Multi-runtime Client App Template and pre-auth bootstrap

The V2-owned Client App Template is multi-runtime: Rust and Python share one language-neutral app manifest and pre-auth client.config.toml. Generate with tools/create_client_app.py --runtime rust|python. Existing apps must preserve their current stable application ID through --app-id and must migrate in tested slices rather than deleting product code.

The pre-auth configuration is read before login and includes service/API origins, independent application surfaces, named auth realms, OIDC issuer/client/resource-audience/callback/scopes, session-cookie policy and tenant-binding policy. It is public, non-secret configuration. It must never contain passwords, client-secret values, bearer tokens or signing keys. Secret values are injected into server-side adapters through an environment/secret-manager reference. A tenant realm and a platform realm use distinct principal namespaces and session cookies. Tenant authority comes only from an authenticated server-side subject binding; pre-auth tenant hints are never authority. Production requires HTTPS and Secure/HttpOnly/SameSite cookies; local-development login is loopback-only.

The Python starter is designed to let existing Python apps such as Terminal adopt the V2 client shape and configuration without changing languages. Current V2 still lacks a qualified Python SDK/network transport, so the generated Python client is an injected adapter boundary and config loader only. Do not claim Python capability calls are live until the adapter is implemented and independently tested.
