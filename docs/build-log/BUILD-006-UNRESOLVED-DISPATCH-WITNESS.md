# Build 6: verified unresolved dispatch takes precedence over a queued row

A trusted adapter can give the existing recovery planner a scoped unresolved
dispatch identity. The witness is positive evidence for reconciliation,
not a receipt, independent closure, execution authority or retry permit.
A queued row for the same task returns `ReconcileUnknownOutcome` even
in the current epoch. It cannot produce a new attempt fence. A witness
for an earlier or later attempt is conservatively unresolved until
independently reconciled. Terminal rows and unrelated queued rows retain
their existing decisions.

The new planner checks exact tenant and app scope, rejects an all-zero
dispatch digest, and bounds witness intake. The original planner entry
point continues with no configured witness source. The caller must
authenticate the witness and its association to the task. No live
authority, journal or SSDB integration is implied by the core check.

Test command: `sh ci/check.sh`, Rust 1.85.0 locked offline, Git disabled
on srv22075. Evidence: `.build-tools/ci-dot-recovery-dispatch-witness/{output,exit}`.
