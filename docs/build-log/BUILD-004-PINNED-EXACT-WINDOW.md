# Build 4: version-pinned exact capture

The trusted embedding can ingest a bounded complete window for an
exact read without loading an entire file. It passes the expected
identity in the authorized exact request and the identity from the
verified producer. V2 requires them to match and be nonzero, the
returned data to fill the window exactly, and the exact-read
grant for the same app and resource. No unknown or stale pin can
turn into a successful shorter preview. The receipt describes the
supplied pin, not an identity independently authenticated by V2.
A different pin conflicts even if the bytes are identical.

- Actual source: `src/tasks.rs` `839ac6cc4fd4cf5eed392e1ef113d1e75d79d6d4`; `src/local_runtime.rs` `28201d0386254b2e5ff481b71639632c481f600a`; `tests/local_runtime.rs` `32614304df9a415a538c97942c5f45515626b8dd`.
- srv22075, `sh ci/check.sh`, Rust 1.85.0 locked offline with
  Git stubbed, exit 0: 69 tests across 12 suites, fmt, strict Clippy
  and release. Regression covers a short input, wrong or zero pin,
  preview grant refusal, exact native result and pin-change conflict.
- No path, connector, package, provider, or live Terminal access was
  exercised. Actual call must verify the signed Terminal dispatch and
  response under the live current scope before ingestion.
