# Build 6F: verify recovered-row CAS against native file-backed SSDB

Parent: `c2ce3ecb621d93f4369fbf8e0c86c7bcc96a6d87`.

`ci/check-ssdb-storage.sh` verifies the 68 exact source blobs of the
[upstream SSDB storage and client crates at 8cf908c](https://github.com/TEST11R/ssdb-grid/tree/8cf908cdb58191fc8eaae2d98c18da84b4f1ba90),
then builds those crates in an isolated two-member workspace with a committed
fixture lockfile. Source files are unchanged; this is not the upstream full
workspace lock. The harness starts no listeners or real services.

The V2 fixture provisions disposable encrypted storage, restores it to a
higher epoch, rejects the old key, and reads the real row version. It applies
the V2 recovery guard with synthetic receipt and closure witnesses, then
lets another native write win before the planned compare-and-set. The
official store rejects the stale V2 CAS, leaving the newer record and source
backup intact. This verifies the local storage primitive and V2 boundary,
not a remote destination, deployed authority, or a qualified V2 deployment.

Rust 1.89.0: `sh ci/check-ssdb-storage.sh PATH_TO_EXACT_SSDB_SOURCE` passed
16 native file-backed tests (15 upstream backup/restore/receipt/generation,
one V2 CAS test), zero failed/ignored. V2 Rust 1.85.0 `sh ci/check.sh` passed
format, Clippy, 34 local tests (zero failed/ignored), and locked release.
No reliance on hosted CI. Next: integrate the confirmed storage boundary
without bypassing the canonical enrolled client and independently verify
a real SSDB service transaction on an authorized disposable setup.

Published: `316ad5cf571282c864965c27e1f5f7e25797e36f`.
