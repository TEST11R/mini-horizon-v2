# Build 4C: scoped task snapshots and bounded retention

Parent: `b0ee5d236f3e226bea98dbd95c6e2770c365f261`.

The in-memory queue exposes an authorized revisioned snapshot (queued revision
1, terminal revision 2); it is not a durable event stream. Embedding maintenance
reclaims queue capacity only at the original task deadline. It removes the
idempotency index together with the task. Original expired submissions cannot
start another attempt; clients must not reuse keys for unrelated work inside
the retention window. Restart invalidates all in-memory handles; no result
survives restart and the former handle cannot be used on the new runtime.

Rust 1.85.0, `sh ci/check.sh`: formatting, Clippy with warnings denied,
16 tests (zero failed/ignored), locked offline release build all passed.
The native queue test checks snapshot revisions and that maintenance before
deadline does not remove either queued work or a retained result. Expiry cleanup
needs a deterministic boundary regression; a real persistent restart remains
out of scope. Next: qualify expiry and scoped resource control, then proceed to
the isolated provider host when the Build 4 gates are documented.

Published: `371b3a1fb6c0d74b7b0afc52bc6a600d51c8ab7d`.
