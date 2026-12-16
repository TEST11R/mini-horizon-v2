# Build 5B: immutable in-memory provider quarantine

Parent: `8ec8a675762090e5eb851ba5e8dcdeb33165d149`.

Quarantine copies only verified inert bytes into a fixed-count/byte-budgeted
store. Identical staging is idempotent; different bytes or metadata cannot
overwrite the same publisher/package/version. To read staged bytes the trusted
controller must reverify the current publisher policy, signature, digest and
core compatibility. Removal reclaims memory. This is not persistent staging,
a provider installer, or authorization to start a process.

Local Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy, locked offline
tests (22 passed, zero failed/ignored), and release build exited zero. Verified
budget pressure, overwrite refusal, re-verification refusal after trust
revocation, and removal.

The managed cloud host compiled a fixed static confinement probe but Bubblewrap
0.12.0 could not create its isolated network setup: `loopback: Failed to create
NETLINK_ROUTE socket: Operation not permitted` (exit 1). Disposable user
namespace creation alone worked. The probe never ran; no platform isolation or
provider activation was qualified. Do not share host networking or weaken the
policy to retry. Continue independent bounded IPC and lifecycle verification;
verify launch separately on a host where the intended confinement is available.

Published: `dd8986dee6ea23285c1192906fb30abfd0ccc25e`.
