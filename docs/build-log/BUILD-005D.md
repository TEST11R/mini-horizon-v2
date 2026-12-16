# Build 5D: repeatable provider isolation preflight

Parent: `ddda7ec679ccbca2e4a1d0bb599b5e70c460505d`.

`sh ci/check-provider-isolation.sh` builds only a fixed static lab fixture
on Linux, creates a disposable host marker, then attempts to run that fixture
behind fresh user and network namespaces, an empty bounded root, a
read-only fixture, cleared environment, dropped capabilities, absolute
external timeout and hard resource limits. The child checks the marker and
host shell are absent, no non-loopback interface is visible, and exact
CPU/address-space/open-file/core limits are inherited. There is no fallback
configuration, real provider binary, package activation, or change to a host
policy. Prerequisites are a compatible C toolchain with static libc,
Bubblewrap, timeout, and prlimit. This is not full isolation qualification;
process limits, authenticated IPC and actual provider lifecycle still need tests.

Local evidence: `sh -n ci/check-provider-isolation.sh` exit 0; static fixture
compiled with warnings denied. The managed host ran Bubblewrap 0.12.0, which
returned exit 1 before the fixture ran: `loopback: Failed to create
NETLINK_ROUTE socket: Operation not permitted`. Keep launch closed; use the
same preflight on an already authorized lab environment that supports the
intended namespaces. Do not retry by sharing the host network.

`sh ci/check.sh` exited zero on Rust 1.85.0: formatting, Clippy, 24 tests
(zero failed/ignored) and release build. The opt-in isolation failure is
separate from these local checks and is not a pass.

Published: `a34318360568b1b33e30cad52187e99251189d7a`.
