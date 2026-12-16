# Build 4A: native-host resource admission

Parent: `dd5158761b0b6a69843b5a9b131983e4f26a15f1`.

Implemented native host CPU/concurrency capacity via the platform parallelism
query and a narrower configured limit. Unknown capacity denies reservation.
RAM and storage are explicitly unknown in this slice, not inferred from host
totals. Native reservations require no worker record or Horizon lease. An
attempt is tied to the issuing runtime and a monotonic ID. Cancellation,
deadline and stale/foreign completion tests verify the slot is released once.
This is in-memory bookkeeping, not operation authorization or OS-level limits.

Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy with warnings denied,
locked offline tests (15 passed, 0 failed/ignored), and release build passed.
Next: connect authorized scoped bindings to a bounded built-in task submission,
cancellation and result path. No shell or arbitrary external execution.

Published: `6ff7959bda6926a66c1abb3f82d527caa673c7cd`.
