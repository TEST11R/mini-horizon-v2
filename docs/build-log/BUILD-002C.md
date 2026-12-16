# Build 2 follow-up: retire and replace scoped application deployments

Parent: `96ab357470de33631938cd1d3f4d9db70ed1e887`.

An authenticated exact app can retire its own in-memory deployment at an
expected catalogue revision. This removes the active manifest while retaining
identity and advancing the revision, so prior bindings cannot be used.
A verified replacement for the same tenant, app and publisher uses another
expected-revision update. Plain duplicate registration cannot reopen it, a
different publisher cannot claim it, and old bindings do not come back when
the original manifest is installed at a new generation. No process is
stopped and no external effect is inferred from retirement.

Rust 1.85.0 `sh -x ci/check.sh`: formatting, Clippy, 38 tests (zero failed
or ignored), and release passed. The regression covers a stale retirement
attempt, refusal of planning/use after retirement, publisher substitution
denial, and fresh binding after replacement without reviving the old one.
No canonical Auth or AMF or production provider activation was claimed.

Published: `b8eea5820366d597e71e42d882cab4992326126a`.
