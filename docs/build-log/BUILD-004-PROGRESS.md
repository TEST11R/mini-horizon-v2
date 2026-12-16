# Build 4: incremental native task progress

The in-process native task API can now return only the events after the
last observed revision for the same opaque ticket. It verifies the
current application and operation grant before inspecting the revision.
A revision ahead of the history is a conflict; the current revision
returns no additional events. The poll does not return result bytes and
is not a persistent or cross-process event stream.

## Verified on srv22075

- Rust 1.85.0: `cargo fmt --all -- --check`.
- `cargo test --locked --offline --all-targets --all-features`: 58
  passed across 12 suites. The new integration test
  `native_progress_replay_is_incremental_and_reauthorized` passed,
  including cross-app denial, revocation, and future revisions.
- `cargo clippy --locked --offline --all-targets --all-features -- -D warnings`.
- `cargo build --locked --offline --release`.
  The release library SHA-256 was
  `914527fccc826630d368b7f809becc5ce0f21dc48e1b27db8847b9e2a63ebe9d`.
- No live provider, SSDB service, Terminal enrollment or remote worker
  was exercised. An earlier two-directory reproducibility run timed out
  before comparison, so the release digest is not reproducibility proof.
