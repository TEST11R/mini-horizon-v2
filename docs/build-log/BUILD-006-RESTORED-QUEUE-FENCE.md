# Build 6: older queued backups cannot authorize replay

Before this change the pure recovery planner could propose a fence for
a queued row read from an older backup after restoration into a new
epoch. That row does not show what happened between the backup and
restore. The planner now requires reconciliation instead and refuses
a queued fence even when the restored row matches byte for byte.
Same-epoch queued recovery remains compare-only; no plan dispatches
or reveals a task result.

Rust 1.85.0 `sh ci/check.sh` passed on srv22075: format, strict Clippy,
62 tests in 12 suites and locked release. The expanded regression
compares older-epoch queued refusal with same-epoch fence eligibility.

The SSDB service fixture now proves its lab receipt on a freshly
inserted task in the restored epoch, not on the historical queued row.
Its compile-only pinned Rust 1.89.0 run in the disposable cloud
fallback verified 190 SSDB input blobs, built the canonical binaries
and passed both upstream parity checks. The two additional inert
enrolled requests for the fresh-task experiment are included in that
fixture's fixed budget; no production grant changes. It did not start
a service or execute the opt-in restore tests. No production replay
or live incident was observed.
