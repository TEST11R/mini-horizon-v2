# Mini Horizon V2

**Status: Native tasks run in memory. The fail-closed AMF adapter boundary and local contract tests are implemented; the canonical mh-amf backend binding, isolated provider activation, enrolled SSDB service and Terminal V4 connection are not qualified.**

Mini Horizon V2 is the capability-oriented successor to [Mini Horizon](https://github.com/TEST11R/mini-horizon). V2 is designed as a shared runtime in which applications declare the abilities they need, the runtime resolves and binds qualified capability providers, and applications consume those abilities through versioned asynchronous contracts.

V2 is not intended to be a copy of the original 24-crate workspace. Existing foundations are mapped for reuse, adaptation, replacement or retirement before implementation begins.

## Start here

Creating a new app? Start with the [Mini Horizon V2 Client App Template](docs/CLIENT-APP-TEMPLATE.md) and its generator, then follow the [client app developer quickstart](docs/CLIENT-APP-QUICKSTART.md). Terminal V4 is the first real validation client, not the owner of the template.

1. [Architecture map](docs/ARCHITECTURE.md) — system layers, planes, trust boundaries and runtime flow.
2. [Original-to-V2 migration map](docs/MIGRATION-MAP.md) — disposition of the original components.
3. [Capability model](docs/CAPABILITY-MODEL.md) — capability identity, provider, lifecycle, grants, bindings and dependencies.
4. [Application bootstrap](docs/APPLICATION-BOOTSTRAP.md) — manifests, resolution, provisioning and readiness.
5. [Execution model](docs/EXECUTION-MODEL.md) — asynchronous tasks, events, workers, quotas and recovery.
6. [Security model](docs/SECURITY-MODEL.md) — authority, tenancy, isolation and fail-closed behavior.
7. [Workforce integration](docs/WORKFORCE-INTEGRATION.md) — external remote workers assigned by Arcum Horizon and their workforce/task lease boundary.
8. [AMF adapter contract](docs/AMF-ADAPTER-CONTRACT.md) — the V2-owned WRAP boundary over canonical mh-amf Guard, catalogue and workflow planning.
9. [Extensibility contract](docs/EXTENSIBILITY-CONTRACT.md) — mandatory core-independent component packaging, verification, isolation, lifecycle and acceptance requirements.
10. [Roadmap](ROADMAP.md) — staged design and qualification gates.
11. [Continuous build directive](docs/checkpoints/V2-CONTINUOUS-BUILD-BUILDER-PROMPT.md) — builder instructions for incremental implementation, tests, CI and verified commits.
12. [Next-builder handoff](docs/checkpoints/V2-NEXT-BUILDER-HANDOFF.md) — latest evidence and concrete next steps.

## Design principles

- **Applications are clients:** Terminal V4 and future products register with the current Mini Horizon instance through the application-client interface. New clients start from the V2-owned [Client App Template](docs/CLIENT-APP-TEMPLATE.md); the template is not a Terminal component. Client registration, manifests, identities and app-scoped bindings are separate from execution workers.
- **Capability/provider catalogue:** apps request versioned capabilities; Mini Horizon resolves those requirements to eligible built-in, installed or remote providers and returns scoped bindings. Catalogue visibility never grants permission.
- **Native host execution first:** Mini Horizon's own host is its built-in default execution target. Its CPU, memory, storage and installed capabilities are managed locally; the host is not a worker entry and requires no Arcum Horizon workforce lease.
- **Remote workforce is optional capacity:** Arcum Horizon may assign external worker instances to a zone under workforce leases. These are separate from the native host and are used only when app placement and authorization policies permit.
- **Distinct reservation semantics:** native host execution uses local scheduler reservations/fencing. Remote execution uses both a Horizon workforce lease (worker availability to the zone) and a Mini Horizon task execution lease (one attempt).

- **Capabilities, not application-owned infrastructure:** applications consume shared runtime abilities.
- **One provider, many isolated consumers:** sharing implementation never shares tenant authority or private application state.
- **Control plane is not execution plane:** registration, discovery and planning do not themselves authorize effects.
- **Async by default:** task submission returns an identifier; progress, result, cancellation and failure are observable independently.
- **Qualification is explicit:** registered, enabled, healthy, qualified, available and granted are different states.
- **Core-independent extensibility:** a compatible future component must be addable without editing or recompiling core source, through stable versioned contracts.
- **Secure extension boundary:** native providers are trusted runtime code; external or third-party providers require process isolation and explicit contracts.
- **Reuse before rewrite:** original components are mapped individually; no blind crate copying or premature framework rewrite.
- **No false readiness:** the AMF adapter can project descriptive metadata, but it cannot authorize or execute without an injected canonical mh-amf backend and the existing destination effect boundary. Unqualified ANP, ZERO, SSDB, Auth and remote execution remain unavailable.

## Client, capability and workforce boundaries

Mini Horizon maintains a V2-owned Client App Template and an application-client catalogue for apps such as Terminal V4, a capability/provider catalogue for the abilities those apps may consume, and a separate remote-workforce projection for external workers assigned by Arcum Horizon. Mini Horizon's own host is the native default execution target, not an entry in the remote workforce catalogue. See [Architecture](docs/ARCHITECTURE.md), [Application Bootstrap](docs/APPLICATION-BOOTSTRAP.md), [Execution Model](docs/EXECUTION-MODEL.md) and [Workforce Integration](docs/WORKFORCE-INTEGRATION.md). These are proposed contracts, not implemented integrations.

## Repository status

- [Native application cutover](docs/build-log/BUILD-004J.md) drains only the retiring deployment. [Deadline checks](docs/build-log/BUILD-004K.md) keep late authorization from publishing results.
- [Provider package and health checks](docs/build-log/BUILD-005H.md) do not activate a process. The real isolation and process-launch gates remain open.
- [SSDB recovery checks](docs/build-log/BUILD-006K.md) use pinned, disposable native storage. Passing them does not qualify an enrolled SSDB service or authorize recovered work to run.

The V2-owned AMF adapter now wraps a trusted CanonicalAmfPort interface, projects versioned AMF service metadata into V2 catalogues without enabling providers, and requires both canonical Guard and destination effect approval for an invocation proof. The port has no default implementation: the actual pinned mh-amf binding, Arcum Auth, live SSDB persistence, ANP transport, remote workforce route, isolated provider launcher, and Terminal V4 Gateway dispatch are not qualified. See [the AMF adapter contract](docs/AMF-ADAPTER-CONTRACT.md) and [the foundation ADR](docs/adr/0001-foundation.md).

With the repository-pinned Rust toolchain, run `cargo fetch --locked` once and then `sh ci/check.sh` for the offline checks. On Linux, `sh ci/check-reproducible.sh` also compares fresh release outputs across build paths.

## Source baseline

The mapping uses the original repository's CP-012 architecture and the December 15, 2026 follow-on commit `8c6eac00625513edde083085932838b2d23b0104`. The original reported 117 passing local tests at CP-012; four follow-on regression tests were not yet run. Those results are not V2 test evidence and do not qualify the original runtime for production.

Original: https://github.com/TEST11R/mini-horizon


## Multi-runtime client template

The V2-owned Client App Template now supports a Rust or Python 3.12 starter from one shared app manifest and non-secret pre-auth configuration. Existing products preserve their verified app ID with the generator option; Terminal V4 adopts the Python runtime. The Python V2 transport remains an explicit qualification gate.


## Canonical AMF runtime

The V2-owned WRAP adapter lives in src/amf_adapter.rs. Its concrete Rust 1.88 canonical SSDB port is isolated in canonical-runtime/ so the Rust 1.85 V2 core does not need to change toolchains. The runtime delegates to the pinned mh-amf wrapper and canonical AMF crates; it does not create a second Guard or workflow planner. It still requires the live tenant SSDB table, Arcum Auth identity, and the destination Shield/Zero effect boundary before production invocation. See docs/AMF-ADAPTER-CONTRACT.md and docs/build-log/BUILD-012-CANONICAL-AMF-PORT.md.
