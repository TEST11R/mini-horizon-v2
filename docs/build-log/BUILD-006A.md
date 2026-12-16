# Build 6A: deterministic, no-effect recovery planning

Parent: `630940bdfb4562c89334dd2d5666caf9c5186829`.

Independent readiness work while Build 5 launch qualification remains open.
The planner consumes scoped recovered rows and creates bounded, deterministic
reconciliation decisions. It rejects an epoch regression, cross-app/tenant
records, duplicates, excessive input, and attempt overflow. It retains
terminal results without authorizing disclosure and fences queued attempts
before reconsideration. Reserved and dispatched tasks both require independent
reconciliation; neither is retried from a crash or transport timeout alone.
No operation is executed, persisted, or retried by the planner.

Reviewed pinned SSDB GRID `8cf908c`: [client v1](https://github.com/TEST11R/ssdb-grid/blob/8cf908cdb58191fc8eaae2d98c18da84b4f1ba90/docs/CLIENT-API-v1.md),
[restore ADR](https://github.com/TEST11R/ssdb-grid/blob/8cf908cdb58191fc8eaae2d98c18da84b4f1ba90/docs/ADR-006-LAB-RESTORE.md),
and [durable receipts](https://github.com/TEST11R/ssdb-grid/blob/8cf908cdb58191fc8eaae2d98c18da84b4f1ba90/docs/ADR-007-DURABLE-RECEIPTS.md).
A restored epoch needs a fresh scoped enrollment. Source revisions are retained
for provenance; after restore an adapter must read the current scope and actual
row revision before a native compare-and-commit. A transport error may leave
an outcome unknown. No engine/client is running or qualified here.

Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy with warnings denied,
locked offline tests (32 passed, zero failed/ignored), and release passed.
The workspace was materialized from 59 files verified against the exact Git
tree in a new local folder. No gateway or development-server changes.

Published: `946dc2e6042c02e5fc439765bab31399f301e786`.
