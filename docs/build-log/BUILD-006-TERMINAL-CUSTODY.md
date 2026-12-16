# Build 6: confirm terminal task custody after recovery

Pair the exact authenticated commit receipt for one terminal metadata
CAS with a separate authenticated current row. Both must encode the
same dispatch/attempt and committed row revision in the same enrolled
epoch. The row must be terminal. A repeated, empty or different
request ID may not substitute for the actual write or fresh read.
This is an inert typed recovery check, not a new storage authority
and not the Terminal V4 product.

Rust 1.85.0 `sh ci/check.sh` exited 0 on srv22075: format, strict Clippy,
62 tests across 12 suites, and a locked offline release. The new test
refused missing or copied receipts, empty/repeated read IDs, nonadvancing
or changed revisions, the wrong epoch and a later attempt. It accepted
the matching exact commit and distinct observation. No payload,
execution permission, native SSDB receipt qualification, or deployment
was produced.
