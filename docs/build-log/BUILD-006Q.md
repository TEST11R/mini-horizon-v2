# Build 6Q — require distinct evidence for the recovery confirmation read

Baseline: `7d7443e3007c9b710a153bed92c8c22fd677dd4a`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The queued-fence confirmation API now requires the trusted adapter's
identity for the fresh read. It rejects a zero identity or reuse of the
write's request identity even with an exact receipt and matching row.
The normal check still requires the current epoch, exact write receipt,
and matching fresh row revision, state, scope and fence. The separate
identity check does not establish freshness by itself.

The live fixture passes through the ID used for the actual libssdb read.
The raw storage fixture supplies adapter-local observation identities
for independently opened reads. The live ordinary client still leaves
confirmation at `MissingReceipt` because its mutation result supplies
a commit generation.

Local evidence: Rust 1.85.0 `sh ci/check.sh` passed formatting, Clippy,
51 tests and locked release. Rust 1.89.0 passed 22 pinned storage tests
including four crash cases, 15 pinned client tests, both upstream live
service checks and the enrolled-client service test.
