# Build 0: Rust foundation

Baseline: main `0cd701f2652ce61f91ed8bd75edc382c388949cd`.
Audit: 12 Markdown blobs, no Cargo workspace, Rust source, test suite or
workflow in the baseline. All input blobs matched their Git hashes. Retained
baseline history and reconciled the stale local-worker wording with the
native-host/remote-workforce split. Direct private Git access was unavailable;
the pinned source was materialized via the authenticated GitHub connector.

Objective: pin a dependency-free toolchain and verify native placement as the
default through the first public Rust API, without adding execution or policy.

Local evidence on Linux x86_64: Rust 1.85.0 (`4d91de4e4`), Cargo 1.85.0,
no warnings. `cargo generate-lockfile --offline` produced the committed lockfile.
The following gates exited zero:

- `cargo fmt --all -- --check`.
- `cargo clippy --locked --offline --all-targets --all-features -- -D warnings`.
- `cargo test --locked --offline --all-targets --all-features`: two passed
  (one unit, one integration), zero failed/ignored.
- `cargo build --locked --offline --release`.
- `cargo test --locked --offline --doc`: zero doctests.

Workflow configuration mirrors the four baseline gates. Hosted success is
recorded only after observing the result for the published commit. The
[foundation ADR](../adr/0001-foundation.md) records frozen local decisions and
blocked external contracts. Build 1 adds typed descriptors and separate
revisioned in-memory registries; no external authority or execution.

Published: `3fa67185a313b573e7f0dfd3365424d6371e1981`.
[GitHub push run 49804517374](https://github.com/TEST11R/mini-horizon-v2/actions/runs/49804517374)
completed successfully for that commit.
