# Build 4: accept an already captured bounded preview window

Terminal's typed read returns one authorized window, not a complete
file image. The V2 local host API now accepts exactly such a
preverified preview window. It does not read a path, enable a provider,
or trust an app-supplied payload. The existing exact resource,
current grant, quota, deadline and idempotency checks still apply.

A captured preview is distinct from a whole-snapshot preview or
exact download. The request is at most 32,768 bytes with checked
end offset, and the returned segment cannot exceed that window.
The source offset is stored rather than applied a second time.
Short and empty data are represented without a source EOF or
FileStat claim. Identical same-mode retries match the old task;
a different segment or a different capture class conflicts.

- Exact source blobs: `src/tasks.rs` `f1cda1450bc14d42dce414ec4e8632f51711b390`; `src/local_runtime.rs` `77131850ead232feb55c7908b2dc8494d91480ff`; `tests/local_runtime.rs` `f78b4d49a442e64d8c65cbd342ad543265c8f5fa`.
- srv22075, `sh ci/check.sh` Rust 1.85.0, Git stubbed and locked
  offline, exit 0: 69 core tests across 12 suites, formatting,
  strict Clippy and release. Tests include a nonzero source offset
  on short/empty data, wrong grant mode, overflow, larger response,
  exact retries and collision across capture classes.
- The preceding core `53915f1c0ee277d38a87df99352259415552e220` separately passed two
  clean offline VPS release builds with byte-for-byte equality:
  library SHA-256 `e07a2b5bd2512d9b3df92e6c50d0eff96ab57bc13b7b25068ad88d497b3d3352`,
  lab example `b266d42622be0b4b972736260e054c902d0fd7242158825f38ad77d3869b00ec`.
  Those digests do not describe this new core.
- Terminal connector accepts an exact signed dispatch and returns
  signed bytes and metadata, not an entire file image. It remains
  responsible for authorized root, FileStat pins and custody.
  No publisher credentials, live file, socket, deployed reader
  or product pilot was exercised.
