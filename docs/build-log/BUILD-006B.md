# Build 6B: reconcile exact receipt and independent closure

Parent: `946dc2e6042c02e5fc439765bab31399f301e786`.

The recovery boundary distinguishes a committed state receipt from an
independent observation that the exact dispatch closed. Neither alone
authorizes terminal publication, result disclosure or retry. The planner
rejects mismatches in app/tenant, task, attempt, dispatch digest or active
epoch. When both verified observations match, it returns only terminal
metadata and the precise comparison revision; nothing is written or started.
An absent or uncertain receipt never becomes authorization to retry.

Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy with warnings denied,
locked offline tests (33 passed, zero failed/ignored), and release build
passed. The new regression covers either evidence missing, both present,
foreign scope, different attempt/digest and stale epoch. No live SSDB,
actual destination closure or qualification of Build 5 is claimed here.

Published: `fc4a33639fdfd73c102c70396b7f7ece2fc7e77c`.
