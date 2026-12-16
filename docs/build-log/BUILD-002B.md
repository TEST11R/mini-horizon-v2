# Build 2 follow-up: deterministic startup order for capability dependencies

Parent: `6133b6b87bc31f90d1a953b746d3d3e3fd1223be`.

Capability records now declare bounded, versioned required dependencies.
Bootstrap tests catalogue availability within the authenticated tenant,
rejects cycles and excessive graphs, and reports any missing dependency.
The startup order is deterministic, puts dependencies first and emits
shared dependencies once. An optional app requirement may still degrade.
This output is discovery/planning only: it creates no binding or grant
and never marks the app READY. Apps must explicitly request operations even
when their descriptors have transitive dependencies.

Rust 1.85.0 `sh -x ci/check.sh`: formatting, Clippy with warnings denied,
37 tests (zero failed/ignored), and release passed. Regression coverage
includes a missing shared dependency blocking the plan, deterministic order
after provisioning its metadata, and rejection of a cycle without publishing
an order for it. No live provider was started.

Published: `2737adc45366ea86518bf5c8ce93a4ca30e93ccc`.
