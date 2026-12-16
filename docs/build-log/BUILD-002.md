# Build 2: Application Client Catalogue and bootstrap planning

Parent: `1826f968c7da59323f32c953a5cb789f475a21e7`.

The registration entry point requires a trusted verifier for the exact manifest,
matches authenticated app and publisher, and derives tenant from the verifier.
Requirements are bounded and duplicate capability requests are rejected.
Planning reports required failures, optional degradation, and sorted candidates
without binding or enabling providers. No path returns READY. The Terminal-shaped
client is only a test fixture. The verifier double is in integration tests; no
canonical Auth or AMF integration is claimed.

Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy with warnings denied,
locked offline tests (10 passed, 0 failed/ignored), and locked offline release
build all passed. Await exact published push result before advancing. Next:
provider lifecycle and scoped authorization without treating discovery as access.

Published: `0358243b5ac1d01f664a59bb85ee2aefc7ac51ab`. The user subsequently
directed that local checks remain the advancement gate. Hosted CI is
supplementary; do not block on it.
