# Draft ANP control composition — 2026-12-28

AI work, NOT RELEASE, not independently reviewed by a human specialist.

- Canonical private ANP upstream 55ee28ca5fd86043597c435e3f8d1b4ceb2bfdf7: 75 exact source blobs verified; 125 registry archives verified. Scoped transport suite: 28 tests passed; optimized ARM64 build passed. Upstream strict lint is not clean (existing constant security assertion).
- Adapter baseline: 16fbf269a80965caf4cef64d04fc8eb014b250c4. Existing legacy transport status remains HOLD; new opt-in diagnostic transport is control-only. Local provisioner supplies identity, TLS, explicit bind and exact configured route; signed discovery checked before and after handshake and each exchange. Compile-time gate rejects ANP_READY changes.
- ERA ARM64 Rust 1.89, exact pinned dependencies, offline lock. Default tests: 4 passed. Feature tests: 5 passed, including three real loopback QUIC mutual-TLS and hybrid identity proof/Ready sessions: A→B, B→A, A→distinct master. Each returned canonical refusal, then revocation closed the connection. No data plane or execution permission.
- Final formatting, scoped all-target strict Clippy, feature tests and optimized release passed. No production Auth, real remote host, service install, live listener, or deployment qualified. No private dependency source included.
