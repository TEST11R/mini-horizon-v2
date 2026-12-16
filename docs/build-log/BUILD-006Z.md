# Build 6Z — verify the recovery witness write-policy boundary

Baseline: `21b026fcbdb059be3079fa17b25d5dd185ba55a4`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

In the disposable live fixture, the enrolled ordinary write grant can
update the witness row with identical bytes. The newly authenticated
witness read returns a higher revision, while a fresh task read still
returns the original queued fence and revision. The recovery guard
returns `RowChanged` for the rewritten witness. A later task rewrite
has another distinct revision and cannot reuse either witness version.

This observed write demonstrates that the ordinary grant used by the
fixture does not enforce insert-only custody. The positive path in
Builds 6X and 6Y requires a trusted writer with exclusive control of
the witness and an insert-only policy. Production admission remains
gated on independently enforcing that custody within the atomic write
boundary.

Local evidence: Rust 1.89.0 `sh ci/check-ssdb-service.sh PATH --live`
passed both upstream checks and both live fixtures. Rust 1.85.0
`sh ci/check.sh` passed formatting, Clippy, all 51 tests and locked release.
