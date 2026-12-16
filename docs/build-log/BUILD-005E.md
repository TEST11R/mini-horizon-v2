# Build 5E: bounded health transport over a preconnected Unix socket

Parent: `a34318360568b1b33e30cad52187e99251189d7a`.

The health channel uses only a Unix socket already owned by the embedding.
The same absolute deadline applies to request write, response header and
response body; failed I/O or invalid replies close the channel. It accepts
only a single-byte healthy or unhealthy status for the expected request.
Nothing binds a listening socket, opens an app-provided path, accepts a new
peer, authenticates a process, or grants readiness or invocation.

Local Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy with warnings
denied, locked offline tests (27 passed, zero failed/ignored), and release all
exited zero. Real local socketpair tests exercise consecutive unique health
requests, malformed status with channel closure, and no-response deadline.
Socketpairs are tests of framing/transport, not process isolation.
No provider was launched.

Next: bind candidate identity/generation and current trust to the supervised
health transition. Keep process activation unavailable until the unchanged
isolation preflight and authentication are verified on an authorized host.

Published: `0732b34f76ff3b22dadff265eac1b9e510b259aa`.
