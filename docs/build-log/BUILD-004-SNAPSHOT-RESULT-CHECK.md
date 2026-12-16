# Build 4: native snapshot result integrity metadata

An already authorized scoped native snapshot result now carries
its resource and generation, returned offset and length, SHA-256,
and native task revision alongside its bytes. The existing byte-only
API uses the same retrieval guard. Hashing happens after current
grant checks and before the final completion deadline check. This
is local integrity metadata, not a signature, authentic capture
proof, enrollment token, or new operation grant.

Rust 1.85.0 `sh ci/check.sh` completed zero on srv22075: format,
strict Clippy, 67 tests in 12 suites and locked release. The existing
byte-result integration now verifies the exact digest/window/task
revision and refuses both bytes and integrity metadata after grant
revocation. Only trusted seeded bytes exercised; no host pathname,
real Terminal operation, provider, or deployment ran.
