# Build 6: restore before completion without replay

The opt-in SSDB service test takes a backup before the inert task's
terminal metadata update and atomic insert of a disposable marker.
After restore, it expects a fresh enrolled epoch with the original
row revision, a missing marker and no eligibility to requeue. Even
with an independently-shaped closure supplied by the fixture, the
typed recovery decision must await committed evidence. The test
does not retry the write or read/claim an actual native protected
receipt. The marker is only a disposable row.

On srv22075 the fixture passed Rust 1.85.0 rustfmt with 2024 edition.
Exact fixture blob `7de86e2747fa5f0c5693bde12632cff57927b9cc` compiled with Rust 1.89.0,
Git stubbed and all 190 exact pinned SSDB inputs
`8cf908cdb58191fc8eaae2d98c18da84b4f1ba90` verified in the allowed
cloud fallback. Both upstream protocol parity tests passed; the
new case was listed in the built binary, not run. No service or
provider started.

Next use `--live` on a socket-capable disposable host with an
appropriately short TMPDIR and the exact sources. Actual user data,
application enrollment, protected custody and strict isolation are
outside this test.
