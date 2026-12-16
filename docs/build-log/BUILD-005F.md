# Build 5F: connection-time Linux peer credential pin

Parent: `0732b34f76ff3b22dadff265eac1b9e510b259aa`.

The Linux adapter checks kernel-reported exact PID, non-root UID and GID
before exposing its health-only channel. Use a new accepted socket for each
child process. It makes no claim about identity after descriptor handoff,
binary identity, confinement, or enabling a provider. The subsystem still
does not spawn or accept a production provider connection.

The Linux dependency is locked rustix 1.1.5. Its
[socket_peercred API](https://docs.rs/rustix/1.1.5/rustix/net/sockopt/fn.socket_peercred.html)
reads [SO_PEERCRED](https://www.man7.org/linux/man-pages/man7/unix.7.html)
rather than trusting IDs sent in the health protocol.

Local Rust 1.85.0: `cargo fetch --locked`, `sh -x ci/check.sh`: formatting,
Clippy with warnings denied, locked offline tests (28 passed, zero
failed/ignored), and release passed. Running as UID/GID 1000, the socketpair
test actually rejected the wrong PID and UID, then exchanged health under
the exact kernel credentials. A socketpair does not prove a new child's
identity. The separate, reproducible opt-in child-process test
`cargo run --locked --offline --example provider_peer_lab` returned exit 2
on this managed host: binding its private listen socket was denied with
`Operation not permitted (os error 1)`, before spawning the fixture child.
The earlier Bubblewrap isolation denial remains separate. Verify both exact
probes on a suitable authorized host; never relax the restrictions.

Published: `23a48d5a52f0f44257c4662f8d19e92955cd9c2e`.
