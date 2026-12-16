# Build 4: native snapshot buffer cleanup under pressure

A new snapshot request can be independently authorized and still
find the queue's memory allowance full of old expired results.
Before allocating for a new task, the queue can now drop only the
old queue-owned snapshot bytes and digest when no native
reservation owns them and their original deadline has passed.
Task states, events and idempotency records are retained. Expired
readback and exact replay still fail with a deadline error.
This neither erases bytes already delivered nor affects external
providers or workers. If capacity is reclaimed the queue rechecks
the new request's grant and deadline before insertion.

- `src/tasks.rs` blob `02a3380b9d655189415ddfbbc5dcf15ce0e9cc57`; `tests/local_runtime.rs` blob
  `a4323631cb019406371e5db56ec11766f7653c7a`.
- The expanded scoped byte test fills the real native budget,
  denies a new request before expiration, admits it after the
  monotonic deadline, and preserves the old Completed history while
  denying result retrieval and exact replay. Wrong app, active
  cancellation and retirement checks remain.
- Rust 1.85.0, `sh ci/check.sh`, exit 0 on srv22075:
  formatting, strict Clippy, 68 tests across 12 suites and locked
  offline release. Git stubbed, no Actions. No change to the
  pinned SSDB fixture, Terminal product or provider activation.
