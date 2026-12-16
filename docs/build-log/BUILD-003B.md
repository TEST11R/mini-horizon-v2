# Build 3 follow-up: choose eligible provider before asking for exact grant

Parent: `cd3f026328bd9e84ff2da8f391734eada5d5e41d`.

Binding must not confuse discovery order with operation eligibility. Candidate
metadata remains deterministic for the bootstrap plan, while binding filters
for an enabled, healthy, qualified provider that serves the requested
operation in the authenticated tenant. Then it chooses deterministically
among eligible versions and asks the configured authority about that exact
scope. A policy denial for the selected provider stops binding; it never
silently selects a different implementation. Existing runtime and generation
checks remain in force, and no provider is enabled by discovery.

Rust 1.85.0 `sh -x ci/check.sh`: format, Clippy with warnings denied,
35 tests (zero failed/ignored), and release passed. The regression shows
a healthy lower-version provider works when the newest is not enabled,
then proves no alternate grant is requested when the now-eligible newest
provider is explicitly denied. Policy is a test double, not production Auth.

Published: `6133b6b87bc31f90d1a953b746d3d3e3fd1223be`.
