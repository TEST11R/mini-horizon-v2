# Build 6: repeat native storage and four abrupt-exit matrices

Exact V2 storage inputs from `c314f2fa44e4773ea152bcec45897735cf8f9b21` and pinned SSDB
`8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`. Rust 1.89.0,
locked offline with Git stubbed, on disposable Dot Cloud, **not
srv22075**. The VPS does not have the exact approved source export
for this check; no transfer or policy exception was attempted.

`sh ci/check-ssdb-storage.sh PATH_TO_PINNED_SSDB --crash` exited 0.
Five native integration suites passed 19 tests: backup, generation
writes, receipts, restore, and V2 recovery. Four selected upstream
tests passed: atomic recovery and lock release, append/compaction
receipt durability, an unprepared-abort fence or no receipt, and no
partial restored destination. Each matrix terminated only its own
temporary test child, and no tracer/injection or ignored case ran.

This is real encrypted native file data and exact recovery evidence
on disposable fixtures. It is not enrolled service operation, a
protected append-only witness, a verified live external effect, or
a change on either server.
