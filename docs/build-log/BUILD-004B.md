# Build 4B: first bounded native task

Parent: `6ff7959bda6926a66c1abb3f82d527caa673c7cd`.

A single-driver in-memory queue executes a fixed checked-add operation on the
native host. It requires a current scoped binding for submission, execution,
cancellation, and observation; there is no arbitrary command, plugin, or remote
execution. The app cannot choose its own tenant. Submission returns a
runtime-scoped handle; per-app/global retention limits bound bookkeeping.
Duplicate inputs under one app's idempotency key reuse the ticket; changed
payload under that key conflicts. Test verifies actual result 42, no result
leak after revocation, cross-app and cross-runtime rejection, cancellation,
saturation, and duplicate handling.

Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy with warnings denied,
locked offline tests (16 passed, zero failed/ignored), and locked offline
release build all passed. No external Auth, AMF, Terminal or durable tests ran.
Local verification is the gate; hosted CI is supplementary.

Build 4 is not complete: add bounded terminal record retention (do not forget
idempotency while retry is valid), explicit progress observations and restart
behavior for in-memory mode; qualify remaining resource accounting without
assuming physical RAM or unrelated storage are safe allocatable budgets. No
ordinary persistent runtime startup or production qualification is claimed.

Published: `b0ee5d236f3e226bea98dbd95c6e2770c365f261`.
