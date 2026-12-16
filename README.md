# Mini Horizon V2

**Status: architecture mapping only — no runtime implementation yet.**

Mini Horizon V2 is the capability-oriented successor to [Mini Horizon](https://github.com/TEST11R/mini-horizon). V2 is designed as a shared runtime in which applications declare the abilities they need, the runtime resolves and binds qualified capability providers, and applications consume those abilities through versioned asynchronous contracts.

V2 is not intended to be a copy of the original 24-crate workspace. Existing foundations are mapped for reuse, adaptation, replacement or retirement before implementation begins.

## Start here

1. [Architecture map](docs/ARCHITECTURE.md) — system layers, planes, trust boundaries and runtime flow.
2. [Original-to-V2 migration map](docs/MIGRATION-MAP.md) — disposition of the original components.
3. [Capability model](docs/CAPABILITY-MODEL.md) — capability identity, provider, lifecycle, grants, bindings and dependencies.
4. [Application bootstrap](docs/APPLICATION-BOOTSTRAP.md) — manifests, resolution, provisioning and readiness.
5. [Execution model](docs/EXECUTION-MODEL.md) — asynchronous tasks, events, workers, quotas and recovery.
6. [Security model](docs/SECURITY-MODEL.md) — authority, tenancy, isolation and fail-closed behavior.
7. [Workforce integration](docs/WORKFORCE-INTEGRATION.md) — local/system workers, Arcum Horizon leased workers, assignments and two distinct lease layers.
8. [Extensibility contract](docs/EXTENSIBILITY-CONTRACT.md) — mandatory core-independent component packaging, verification, isolation, lifecycle and acceptance requirements.
8. [Roadmap](ROADMAP.md) — staged design and qualification gates.

## Design principles

- **Horizon-owned remote workforce:** Arcum Horizon assigns remote workers to zones under explicit workforce leases; Mini Horizon reconciles and schedules them locally.
- **Local workers stay local:** local/system workers use zone capacity and have lease-out/export disabled by default. They do not require a Horizon workforce lease, but still require local authorization.
- **Two lease layers:** a Horizon workforce lease grants zone availability; a Mini Horizon execution lease reserves a worker for one task attempt. They are never interchangeable.

- **Capabilities, not application-owned infrastructure:** applications consume shared runtime abilities.
- **One provider, many isolated consumers:** sharing implementation never shares tenant authority or private application state.
- **Control plane is not execution plane:** registration, discovery and planning do not themselves authorize effects.
- **Async by default:** task submission returns an identifier; progress, result, cancellation and failure are observable independently.
- **Qualification is explicit:** registered, enabled, healthy, qualified, available and granted are different states.
- **Core-independent extensibility:** a compatible future component must be addable without editing or recompiling core source, through stable versioned contracts.
- **Secure extension boundary:** native providers are trusted runtime code; external or third-party providers require process isolation and explicit contracts.
- **Reuse before rewrite:** original components are mapped individually; no blind crate copying or premature framework rewrite.
- **No false readiness:** unqualified ANP, ZERO, SSDB, AMF, Auth and remote execution remain unavailable.

## Worker workforce boundary

Mini Horizon maintains an execution-facing catalogue containing local/system worker instances and remote workers assigned by Arcum Horizon. It does not own the global remote workforce catalogue or issue remote workforce leases. See [Workforce Integration](docs/WORKFORCE-INTEGRATION.md). This is a proposed contract, not an implemented integration.

## Repository status

The repository was confirmed empty before this architecture baseline was written. The current repository establishes documentation only, including the mandatory extensibility design. It does not claim that any V2 component, provider installer/loader, scheduler, protocol or security control has been implemented or tested.

## Source baseline

The mapping uses the original repository's CP-012 architecture and the December 15, 2026 follow-on commit `8c6eac00625513edde083085932838b2d23b0104`. The original reported 117 passing local tests at CP-012; four follow-on regression tests were not yet run. Those results are not V2 test evidence and do not qualify the original runtime for production.

Original: https://github.com/TEST11R/mini-horizon
