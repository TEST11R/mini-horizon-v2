# Build 6C: reproducible canonical SSDB client contract fixture

Parent: `fc4a33639fdfd73c102c70396b7f7ece2fc7e77c`.

Materialized eight exact blobs from
[SSDB GRID 8cf908c](https://github.com/TEST11R/ssdb-grid/tree/8cf908cdb58191fc8eaae2d98c18da84b4f1ba90/libssdb).
The opt-in fixture verifies each source blob, copies only those files to a
private temporary workspace and tests the official libssdb client feature.
The separate standalone lockfile pins resolution for this fixture; it is
not an assertion that it is the upstream whole-workspace lockfile. No
SSDB engine, socket, credential or live data is used by this fixture.

`sh -n ci/check-ssdb-client.sh` succeeded. The original Rust 1.85 attempt
failed before compiling the client because the resolved sha2 0.11.3 requires
Rust 1.88. The fixture now explicitly uses Rust 1.89.0, in line with upstream
workspace policy, without raising V2's current baseline. After
`cargo fetch --locked` for the isolated fixture,
`sh ci/check-ssdb-client.sh PATH_TO_EXACT_LIBSSDB` ran ten canonical
client/negotiation tests; zero failed or ignored. Local V2 Rust 1.85.0
`sh -x ci/check.sh` also passed all formatting, Clippy, 33 tests
(zero failed/ignored), and release build. Aligned V2's Linux rustix pin to
1.1.6 to match the reviewed client line. This doesn't add libssdb to V2
or claim an engine-backed restore.

Published: `d94210ae8304ac21a9d39691bdad8d55f7b5d457`.
