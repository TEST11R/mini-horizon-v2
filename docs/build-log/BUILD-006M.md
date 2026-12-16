# Build 6M — pin the local SSDB service peer in recovery fixtures

Baseline: `e93bd195a10de8dff53466aa81447ad9aa3f8571`. Pinned SSDB:
`8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

Both sides of the recovery fixture now reject a substituted Unix socket,
peer UID or peer GID before encoding a request, even when the endpoint
presents matching enrollment metadata. The existing scope, policy, request
identity and row-version checks still apply. This is fixture validation
against libssdb, with no new authority or runtime storage adapter.

Executed in the disposable local Linux workspace:

- Rust 1.85.0: `sh ci/check.sh` passed formatting, Clippy, 51 tests
  and locked release. The two remapped release builds from
  `sh ci/check-reproducible.sh` produced byte-identical artifacts.
- Unchanged `sh ci/check-provider-isolation.sh` with Bubblewrap 0.12.0
  and `cargo run --locked --offline --example provider_peer_lab` both
  exited successfully. They are separate probes and did not qualify
  a provider launched under the production supervision path.
- Rust 1.89.0: `sh ci/check-ssdb-client.sh PATH/libssdb --fetch` passed
  15 tests. `sh ci/check-ssdb-storage.sh PATH --crash` passed 22 tests,
  including all four exact upstream SIGKILL cases.
- Rust 1.89.0: `sh ci/check-ssdb-service.sh PATH --live` built the desk
  and guardian binaries and passed both upstream checks and the live
  enrolled-client smoke test. Two enrolled clients used Unix sockets
  with disposable data. The test checked a versioned update, rejection
  of a stale update, scope separation and backup/restore. It did not
  exercise enrollment after restore or a Mini Horizon runtime adapter.

On `srv22075`, Fleet transferred a checksummed source-history export after
direct GitHub HTTPS returned an authentication error. The gateway staging
files were removed after successful transfer. The source verifier matched
107 files at `7246c384d4960df8e14b0679333d72bec9e31676`. With Rust 1.85.0
and a sibling target directory, `sh ci/check.sh` and the separate child-peer
lab (executed as an unprivileged account) both passed. The unchanged
Bubblewrap 0.9.0 preflight failed as that account with
`loopback: Failed RTM_NEWADDR: Operation not permitted`. That host has not
qualified provider confinement. The local SSDB service result above is
separate from the Fleet host evidence.

Terminal V4 source was located in `TEST11R/arcum-terminal-v4` at
`a7563bd182940c294979f164f079b25e31c9add6`. Its integration register
describes the original Mini Horizon embedded SDK probe. Advancing a V2 pilot
requires the actual application-client composition and applicable authority.
