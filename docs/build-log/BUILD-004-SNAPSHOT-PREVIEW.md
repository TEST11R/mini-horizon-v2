# Build 4: explicit bounded previews over complete trusted snapshots

Native `read-preview` is separately authorized from `read-slice`.
The trusted embedding supplies a complete captured snapshot; range
selection is capped at 32,768 bytes for previews. A short preview
or empty result at the exact end succeeds, an offset beyond the
snapshot or oversized request fails, and exact reads keep their
prior semantics. The result records requested and actual length,
read mode and whether it ended at the captured boundary. Duplicate
request identity compares the mode and requested window even if
different requests would both result in empty bytes.

On srv22075, Rust 1.85.0 `sh ci/check.sh` exited zero with formatting,
strict Clippy, 67 tests in 12 suites, and locked offline release.
The expanded byte-result integration covered a 32 KiB request over
a tiny snapshot, empty EOF, wrong mode, past end, oversize and
idempotency conflict. No path, actual file capture or Terminal route
was used in this V2 fixture.

The Terminal Bridge v1 FileRead limit is 32,768 bytes at pinned
Terminal source `92ffdab`. Its unpinned preview permits short
results; expected FileStat identity keeps pinned download ranges
exact. The older one-request CLI permits larger seeds, so keep
future acceptance seeds below 32 KiB unless that separate CLI is
updated. Do not substitute a snapshot boundary for native FileStat
identity or enable a product selector on this lab evidence.
