# Build 5P — require launch-intent audit acknowledgement

Baseline: `3a12bbc839effe47c39de1b15d62286bb26f26e0`.

The trusted pre-spawn boundary now requires an audit adapter. It passes
the exact tenant, native host, staged installation, verified manifest and
observed authority revision to that adapter. The adapter's contract
requires a durable intent identity and treats an uncertain write as
unconfirmed. The boundary checks current package trust and authority
again after the intent acknowledgement. The backend receives the sealed
image, accepted authority revision and intent identity only after those
checks succeed. An intent can remain recorded if authority changes
during the write. Spawn and completion need their own evidence.

The supervised Linux fixture uses an in-memory audit stand-in. It rejects
an absent adapter and an unconfirmed write, then verifies that an intent
acknowledgement cannot override an authority change. Its approved launch
still passes the kernel peer check and the stale-installation closure
test under the existing strict Bubblewrap policy. The real SSDB audit
adapter and durable installation identity remain open.

Executed locally with Rust 1.85.0 and Bubblewrap 0.12.0: formatting,
Clippy, 51 tests and locked release through `sh ci/check.sh`, both
standalone probes, the combined supervised probe, and byte-identical
release comparison.
