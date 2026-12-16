# Build 4 follow-up: enforce the deadline after final authorization

Parent: `746eb15c687957cb19ceba823d320acaa82c69a7`.

Native completion now checks the same reservation's deadline after the
final operation-authority callback, before evaluating input or exposing
a result. If authority replies too late, the task expires without a sum
and releases its slot exactly once. A denial also releases that exact
reservation, without giving a result. Idempotent replay checks retention
after revalidating the old binding, not before entering that callback.

Rust 1.85.0 `sh -x ci/check.sh`: formatting, Clippy, 44 tests (zero failed or
ignored) and locked offline release passed. The integration regression lets
only the final authority reply run past the deadline, checks the expired
snapshot and progress, and completes another app's operation using the
released slot. In-process native work only; no deployment.
