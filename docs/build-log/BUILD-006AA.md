# Build 6AA — verify pinned SSDB source copies without Git

Based on V2 `8c0cc1f38083e26c186319280f9a7711e7cbf8d4` plus the verified srv22075 source and
Rust toolchains. Client, native storage and service harnesses copy the same
pinned inputs as before without requiring a Git executable. The shared
helper checks the expected blob digest on the bytes it actually copies,
refuses non-regular files and symlinked path components, and only writes
to an empty disposable destination outside the input tree.

The VPS ran syntax checks for the three updated harnesses and
`python3 ci/test-copy-pinned-fixture.py -v`. The fixture verified exact
bytes and tested refusals for a wrong hash, duplicate path, traversal
and a symlinked ancestor. All six script/manifest blobs were compared
to the tested VPS bytes before this checkpoint was published.

The full pinned SSDB export transfer and service test are a separate
qualification. No live SSDB, isolated provider, or Terminal V4 pilot
is claimed by these checks.
