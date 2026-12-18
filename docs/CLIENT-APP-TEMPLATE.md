# Mini Horizon V2 Client App Template

**Ownership:** Mini Horizon V2
**Role:** First-party reusable starter for every new application client
**First real validation client:** Arcum Terminal V4

## 1. The template belongs to Mini Horizon V2

The Client App Template is maintained in this repository under templates/client-app/. It is a reusable application scaffold, not a separate product and not a Terminal-specific module.

Every generated app receives its own application ID, publisher identity, manifest/version, configuration, data ownership, deployment lifecycle and product code. The generated apps share the same V2 client integration pattern and may consume the same compatible providers, but never share application authority or private state.

The template is not a privileged "god app". It does not own the provider registry, install arbitrary code, grant permissions, or execute outside the authority of the current app identity.

## 2. What the common app body contains

The template provides the common structure that should not be reinvented for every product:

- application metadata and capability requirement declaration;
- a small app-facing V2 adapter boundary for compatibility planning and scoped operation binding;
- product-owned extension points for UI, domain logic and workflows;
- explicit handling for required, optional, missing, incompatible, denied and revoked capabilities;
- a clear separation between app-owned state and V2-owned infrastructure;
- a version-pinned SDK dependency and a reproducible generation path.

It intentionally does not prescribe a UI framework, database schema, product domain model or visual design. Those belong to the generated application unless a separate reusable V2 capability is approved.

## 3. Generate an app

From the Mini Horizon V2 repository:

~~~sh
python3 tools/create_client_app.py \
  --name "Example App" \
  --slug example-app \
  --publisher example.publisher \
  --output ../example-app
~~~

The generator creates a new directory and refuses to overwrite a non-empty destination. It pins the generated app to the exact V2 revision used to generate it. For local template tests, --sdk-path uses a path dependency instead of a Git dependency.

Generated structure:

~~~text
example-app/
  Cargo.toml
  README.md
  app.manifest.toml
  src/
    lib.rs
    main.rs
    product.rs
~~~

The generated main.rs is deliberately a local scaffold entry point, not a fake service connection. The trusted V2 embedding must authenticate the application, construct the runtime and supply its scoped LocalClient.

## 4. Capability use and missing-capability path

An app declares capability IDs, compatible contract versions and exact operations. V2 resolves those requirements against eligible providers and canonical authorization. A plan is not a grant; a provider candidate is not proof of readiness; a binding is operation-scoped.

When the requested reusable ability is missing or incompatible:

1. V2 reports the exact capability/contract gap and keeps the required feature blocked.
2. The app or publisher submits a capability proposal with the use case, operations, typed inputs/outputs, effects, data scope, permissions, dependencies, platform constraints and resource bounds.
3. V2 deduplicates the proposal and reviews whether the ability is platform-reusable or belongs in one app.
4. V2 assigns the stable capability ID and freezes a versioned contract before provider implementation.
5. A compatible provider is implemented in the V2 ecosystem, not as an app-private fork.
6. Compatibility, security, tenant isolation, lifecycle, failure, resource and regression tests are run.
7. The provider is signed, qualified and registered as a candidate. Registration does not enable it or grant it to consumers.
8. Canonical authority separately grants exact operations to the requesting app/tenant. V2 then resolves and binds the eligible provider.
9. Existing apps can request the new compatible contract through their manifest; no provider code is copied into each app.

The full proposal lifecycle and current implementation status are in Capability Acquisition.

## 5. Current implementation boundary

The current V2 crate provides an in-process Rust API. It does not yet provide a standalone network client protocol, UI framework, generic typed invocation for every capability, durable app catalogue, or the complete persisted proposal/review workflow.

This first template slice is therefore honest about the current SDK surface: it can inspect a capability plan and request an exact operation binding through LocalClient. It does not claim to invoke arbitrary providers. The remaining client transport, typed operation invocation and capability-acquisition gates must be implemented and qualified in V2 before the template is described as a complete production app runtime.
