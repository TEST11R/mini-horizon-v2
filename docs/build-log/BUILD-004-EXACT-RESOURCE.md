# Build 4: exact resource for native tasks

The built-in bounded arithmetic task can now use an explicit exact
resource from the app adapter and the trusted native driver. Submit,
start, finish, snapshot, incremental progress, and cancel check the
current operation grant and the supplied resource generation. The
unscoped APIs cannot consume a scoped task. A wrong target is not
inferred from a binding, ticket or attempt. No external operation,
execution provider or remote worker was activated.

On srv22075, Rust 1.85.0 `sh ci/check.sh` exited 0: formatting, strict
Clippy, 60 tests in 12 suites, and locked offline release passed.
The extended `resource_binding_rechecks_exact_app_target_and_current_generation`
regression refused neighboring and stale resource scopes and unscoped
use, accepted the exact live resource, then refused the saved result
when the generation rotated. The first build's missing type import
was fixed before the successful clean check sequence.

## Separately verified preceding source fe07fe6

On the same VPS the three pinned Terminal lab tests passed under Rust
1.89.0, locked and offline with Git unavailable to the harness. A clean
two-directory Rust 1.85.0 comparison of that preceding source exited
zero, with matching SHA-256 for both paths:

- Library: `c6e04335688ed2e04968669c2a1d98004967bf43ef4969793187d407eb11c7d0`
- Lab executable: `002026ae7742c15d57aa1d4843ec043944e3be359c581fbb1de51803bb999894`

These are not reproduction hashes of the new scoped-task code. Next
rerun the pinned Terminal lab through exact-resource submit and polls;
the real Terminal product enrollment/current Ship authorization is
still a distinct gate.
