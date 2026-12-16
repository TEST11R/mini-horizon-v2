# Build 5A: isolated-provider package verification

Parent: `0ab17d16f16746825e96b2c6aee92523691bf2dc`.

Add a detached typed v1 manifest and inert, bounded artifact verification.
The signing input starts with a package-specific domain, fixed format
version, length-prefixed logical IDs, fixed-width big-endian versions,
sorted bounded operations, artifact size, and SHA-256. No filesystem paths,
archive extraction, shell, runtime loading, or process launch are admitted.
A trusted embedding chooses the exact publisher/package/key, rather than
taking a bundled key at face value. Signature and content verification do
not authorize installing, enabling or invoking a provider.

Package signing is separate from Auth/AMF and does not define their formats.
Pinned primitives: [ed25519-dalek 2.2.0 strict verification](https://docs.rs/crate/ed25519-dalek/2.2.0)
and [RustCrypto sha2 0.10.9](https://docs.rs/crate/sha2/0.10.9), both with
default features disabled. Exact crates.io sources and checksums are in
Cargo.lock. Local `cargo generate-lockfile`, `cargo fetch --locked`, and
`cargo tree --locked --offline` exited zero. Fresh workspaces fetch the
locked dependency set once; formatting, Clippy, tests and release then
run without network dependency resolution. This is not a full supply-chain audit.

Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy with warnings denied,
locked offline tests (21 passed, zero failed/ignored), and locked offline
release build passed. Actual Ed25519/SHA-256 fixtures cover a valid package,
altered manifest, altered bytes, untrusted/revoked key, format and core mismatch.
The fixtures are inert bytes, not a qualified provider process. Next: an
immutable staging store, fresh trust recheck, and independently proven OS
isolation before any external process starts.

Published: `8ec8a675762090e5eb851ba5e8dcdeb33165d149`.
