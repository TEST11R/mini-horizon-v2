# Build 6: a late witness blocks queued-fence confirmation

The new witness-aware check first verifies the exact committed fence receipt
and an independent fresh row read. It then checks bounded trusted unresolved
dispatch evidence, using the same scope and digest validation as planning.
A same-task witness prevents a previously valid fence from being used even
to consider a fresh attempt. A malformed or foreign witness fails closed;
an unrelated valid witness is not a blocker.

The proof source must be authenticated by the embedding, and the
confirmation does not reserve, execute, or assert atomic admission. No
journal connector or SSDB service was used for these core checks.

`sh ci/check.sh` uses Rust 1.85.0 locked offline on srv22075 with Git
disabled. Logs: `.build-tools/ci-dot-recovery-late-dispatch-witness/{output,exit}`.
