# Build 6: signed late witness invalidates stale native preflight

The exact pinned encrypted-file SSDB lab prepares an inert follow-up
compare-and-set against the confirmed queue row. A write preflight predicts
a native generation, but does not reserve it. A genuinely signed ordered
append advances the native generation while leaving the same queue row
unchanged. The stale-generation write then returns a native conflict
without mutating the queue. The separately scoped witness read still
denies V2 confirmation of a fresh attempt.

The earlier signed launch-intent and no-provider-start assertions are
preserved. No real work, listener, outside effect or closure is exercised.
The locked offline Rust 1.89.0 run used 190 verified SSDB 8cf908c source
files and the same 18 verified V2 library/build files as the preceding
lab. The three selected tests in `sh ci/check-ssdb-ordered-local.sh
PATH_TO_EXACT_SSDB_SOURCE` passed. Disposable Dot Cloud evidence:
`v2-resume/0102-late-witness-admission-race/{output,exit}`.
