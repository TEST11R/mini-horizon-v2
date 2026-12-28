# Canonical AMF non-yanked dependency pin in V2

AI work, NOT RELEASE, not independently reviewed by a human specialist.

The canonical AMF pin changes from a71d5aa57d01c752aba6074050e9cb1c13415643
to 5223344372bc49a2845615b3c590deb4b20a86d8 (dependency-only upstream
candidate, verified original source tree; 364 ordinary workspace tests,
strict Clippy and optimized ARM64 build). The old exact Serde 1.0.229 is
yanked; the new canonical dependency exact Serde/core/derive 1.0.230 is
non-yanked, JSON remains 1.0.154. The canonical wrapper source, native
SSDB implementation and signed connector code are unchanged.

ERA ARM64 Rust 1.89.0, offline locked dependency graph. The authorized
local Git-source replacement retained exact upstream source files and
normalized only Cargo package metadata and exact revision; normalized
manifest checksums refreshed, all source checksums unchanged.
- 12 ordinary canonical-runtime tests passed, one opt-in native test
  ignored in the default run; strict all-target Clippy and optimized
  release build passed (job_89301684d14c).
- Actual pinned native SSDB signed connector seed and reopened phases
  passed after real engine/process restart (5.34s and 3.37s,
  job_3828ae85b4c2). Exact signed record and scope readback and consumed
  grant replay denial remain covered. Synthetic publisher/destination;
  no live authority or deployment.

This is the V2 canonical dependency qualification, not ANP transport
readiness or full production activation. The platform client adapter
must use this exact canonical pin and the matching independently
qualified platform Serde dependency line.
