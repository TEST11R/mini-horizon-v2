# Build 5G: strict detached manifest decoding

Parent: `23a48d5a52f0f44257c4662f8d19e92955cd9c2e`.

Package admission now accepts only a bounded canonical, versioned detached
manifest encoding. Decode rejects truncation, trailing bytes, oversize input,
invalid identifiers/version fields, duplicate operations and alternate ordering.
The canonical signed input round-trips byte-for-byte. This parser has no
filesystem, archive or host process capability. As before, parsing does not
supply publisher trust or a grant, and artifact launch remains unavailable.

Rust 1.85.0, `sh -x ci/check.sh` passed formatting, Clippy with warnings denied,
locked offline tests (29 passed, zero failed/ignored), and release. The new
test checks every truncated prefix, duplicate/unsorted operations, oversized
and extended inputs, and the actual signature of a round-tripped manifest.
Independent confinement and separate child tests remain blocked on this host.

Published: `db38aae830eb3a716d75f536d3a5b5e1500898ad`.
