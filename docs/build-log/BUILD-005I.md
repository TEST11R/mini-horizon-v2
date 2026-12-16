# Build 5 follow-up: one deadline for the entire supervised health observation

Parent: `f9a1e315679369b34db2a3984479f3b140ff1b4a`.

A supervised health observation has one absolute deadline covering the
first package custody and publisher check, the complete socket exchange,
and the final custody and publisher check. An expired pre-check never
sends a request. A valid reply followed by a late post-check is discarded.
The observed channel closes on either failure; the embedding's trust
callback cannot be preempted and its late answer never extends the budget.

Rust 1.85.0 `sh -x ci/check.sh`: format, Clippy, 48 tests (zero failed or
ignored) and locked offline release passed. The Linux socketpair regression
ran unprivileged and covered late publisher responses on both sides of the
exchange, including a timely healthy reply that was discarded. This is
not a real child launch, isolation qualification, or activation.
