# Build 6R — verify durable launch audit rows over the enrolled SSDB service

Baseline: `590a6eb358eb9fe991ea8990a42c2e9216182e4c`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The live service test inserts a synthetic launch intent through the
enrolled typed client, stops the service, and reads the exact event and
authority revision after restart. The outcome row is absent until
explicitly written. A second private enrollment sees no intent at the
same row ID. SSDB rejects an insert that attempts to replace the existing
intent. After a separate outcome insert and another restart, both exact
rows are visible and the intent retains its original revision. The
fixture outcome records abandonment before spawn.

This test exercises durability, private scope and separate event custody
using disposable rows. The runtime LaunchAudit adapter still needs a
durable installation identity and verified receipt semantics. The fixture
does not define the production schema or launch a provider.

Local evidence: Rust 1.89.0 `sh ci/check-ssdb-service.sh PATH --live`
built the pinned service and passed both upstream checks and both live
fixtures. Rust 1.85.0 `sh ci/check.sh` passed formatting, Clippy, all 51
tests and locked release.
