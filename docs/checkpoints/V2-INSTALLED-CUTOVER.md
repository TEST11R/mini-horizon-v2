# Advance an installed application's authoritative revision

An attached V2 app can move to the exact newer revision returned by its installed authority without restarting the runtime or affecting other applications. The operation compares the exact old local pin and rejects a stale or guessed successor, publisher changes, rollback to an older manifest, and unavailable authority. The authority's generation is retained even when intervening generations were not observed. The predecessor's local native tasks and recorded results are fenced; the transition issues no new access and does not establish external operation closure.

On Linux, Rust 1.85.0 `sh ci/check.sh` passed formatting, strict Clippy, all 94 tests across 13 suites, and the locked offline release. The installed registration tests exercised both stale and valid authority decisions, old task fencing, and continuation of another app's live reservation.

This provides lifecycle support once a durable authoritative source is wired. It is not a live database recovery or cross-host Terminal test.
