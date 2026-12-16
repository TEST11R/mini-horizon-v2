# ADR 0001: First local vertical slice

Frozen for Builds 0–2 unless superseded by a checked-in ADR; this is not a
public wire ABI or authorization qualification.

| Area | Decision | Boundary |
|---|---|---|
| Toolchain | One modular Rust 2024 library, Rust 1.85.0 with rustfmt and Clippy; checked-in lockfile; no Build 0 dependencies. Run the same offline/locked checks locally and in CI. | New dependencies require review, exact locked resolution, and provenance review. |
| IDs and versions | Use distinct opaque ID types and bounded, lowercase ASCII dot-separated logical identifiers. Match exact contract major and explicit supported minor ranges. Reject unknown schema majors and incompatible ranges. | In-memory first slice does not sign/parse external bytes. Canonical signed encoding and wire negotiation are blocked until the external contracts are reviewed; do not sign Rust debug output or treat JSON layout as frozen. |
| Clients | Register validated manifests against an authenticated app/tenant identity supplied through an interface. Store clients separately from provider and remote workforce records; manifest identity is not authentication. Lower/equal update revisions must not replace current records. | Auth is canonical. Without a canonical identity adapter, production registration is unavailable. |
| Capabilities and providers | Separate interface ID/version, provider ID/version, and installation. Resolve compatible versions deterministically and never invoke a provider during resolution. | A staged provider may perform only bounded health/handshake checks; no app calls until enablement and an authorized binding. |
| Grants and bindings | Bind exact tenant, app, provider, capability, operation, generation and grant revision. Recheck at use; absent or stale authority denies. | AMF and destination authority are canonical. Fakes only in tests, not production defaults. |
| Placement and resources | Native host is a target, not a workforce entry. It uses measured capacity or explicit unknown values and budgeted local reservations. | Remote workforce requires separately verified assignment and two distinct remote leases; no remote dispatch in this slice. |
| Tasks and attempts | Return an app/tenant-scoped task handle; separate submission, observation, result and cancellation. Terminal states are immutable. Give each attempt a fenced generation; stale completion cannot publish a result. | Cancellation is not rollback. Never automatically retry ambiguous non-idempotent effects. No durable promises before SSDB qualification. |
| Errors and audit | Separate invalid input, conflict/stale revision, denial, missing dependency and unavailable capability. Audit decisions and generations without secrets or payload content. | Fail closed when required evidence or audit cannot be produced. Audit schema/retention for production remains provisional. |

Build 0 is accepted only if formatting, lint, unit/integration tests, and a
release build run successfully from the locked source. CI is only considered
verified after an observed successful workflow run.
