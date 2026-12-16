# Build 6: generation fence after signed witness and before terminal write

After a valid signed witness read, an upstream native preflight
predicts generation 4 without reserving it. A different authenticated
native write advances the RACK. The old commit is rejected even
though its guarded V2 task row version did not change. After a fresh
checked witness read, task row observation and root generation read,
a new exact generation-bound CAS succeeds. Its receipt replays only
with the original generation precondition; changing the base with
that same committed request ID is refused.

This extends the V2 file-only signed witness test. No change to
the upstream source, core API or production authorization. The
outside effect closure and actor credentials are test fixtures.

- Exact `ci/fixtures/ssdb_signed_ordered_witness.rs` blob `311416fa4cde267ad6a47ec9b3fc87221717bdc5`,
  SHA-256 `6e53054c33428429d38ca163111cfb45d66c704cf2ba6a8d588b0a0cc735a4fc`.
- Rust 1.89.0 locked offline, Git stubbed, pinned SSDB 190-file
  export `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.
  `sh ci/check-ssdb-ordered-local.sh PATH_TO_EXACT_SSDB_SOURCE`
  passed two upstream cases and the V2 composition, exit 0, on
  disposable Dot Cloud. Fixture formatting passed Rust 1.85.0.
- No enrolled service, Terminal pilot, or deployment was exercised.
  Authenticated product effect closure and a protected enrolled
  wire receipt remain separate.
