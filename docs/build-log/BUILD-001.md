# Build 1: scoped in-memory metadata

Parent: `3fa67185a313b573e7f0dfd3365424d6371e1981`.

Objective: validate typed logical IDs and in-memory contract versions; separate
client, capability and provider records; reject duplicate registrations, stale
client updates, incompatible contract versions and cross-tenant discovery.

Changes: `src/contracts.rs`, `src/registry.rs`, the `src/lib.rs` module exports,
and `tests/registries.rs`. Internal maps are ordered and tenant-scoped. Each
provider descriptor declares one offered capability in this slice. Metadata is
not authenticated identity, a provider binding, or a grant. Registries are not
exposed on a socket. The remote workforce has no registry entry point.

Evidence on Rust 1.85.0: `cargo fmt --all -- --check`;
`cargo clippy --locked --offline --all-targets --all-features -- -D warnings`;
`cargo test --locked --offline --all-targets --all-features` (six passed,
none failed or ignored); `cargo build --locked --offline --release`.
All four exited zero. No external integrations exercised. Hosted CI evidence
is recorded once observed for the published commit.

Next: add the authenticate/register/resolve flow with required and optional
requirements; do not mark a client ready without eligible scoped bindings.

Published: `1826f968c7da59323f32c953a5cb789f475a21e7`.
[GitHub push run 49804874257](https://github.com/TEST11R/mini-horizon-v2/actions/runs/49804874257)
completed successfully for that commit.
