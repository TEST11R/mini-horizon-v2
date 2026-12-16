# Build 2: fingerprint the exact accepted app manifest

A V2 registration receipt now identifies the exact accepted
manifest, including the typed client and publisher, full manifest
version, the ordered capability declarations, required flags,
operation sets and compatibility bounds. The fingerprint validates
structure and uses explicit length prefixes, field ordering and a
V2-specific SHA-256 domain. The tenant and the caller's proof
remain separate. A hash cannot authenticate a publisher or grant.

The regression differentiates same-version changes including
capability operations and ordering, rejects malformed manifests,
checks the enrollment/current view and denies old readback after
replacement. No externally supplied hash bypasses the configured
verifier. This is not a new Terminal or Arcum Auth wire format.

- `src/bootstrap.rs` blob `52a59dd5380ab2572eb126a7e976ac0faef35077`,
  `tests/bootstrap.rs` blob `83fb12fa91b2847b7053613761c6b8f6aa47ac9f`.
- `sh ci/check.sh`: Rust 1.85.0 on srv22075, offline, Git stubbed,
  exit 0, all 69 tests across 12 suites, formatting, strict Clippy
  and locked release. Source stage `dot-build-app-fingerprint-fixed`.
- Separately the preceding V2 core `e467e457dc53cde534d3067817262e5523fec379`
  passed two clean source-directory builds via `sh ci/check-reproducible.sh`
  on srv22075. Both pairs matched byte for byte: library SHA-256
  `3e578d072d9e320b26248cd962402cfba120eed7768234e666ae8d30687d3a31`,
  lab example `e47f3d09996a2f57b1cfed2dfcf854b201ee5d2e44de1d690930e29b1b82f2c5`.
  These hashes are not for this manifest change.
- No GitHub Actions, live enrollment, product grant, provider or deployment.
