# Build 4: reclaim expired built-in reservations on saturation

An expired local arithmetic attempt can occupy capacity when an
embedding has not called maintenance yet. On saturation only, the
built-in queue releases expired running reservations, marks those
tasks expired and leaves their task/idempotency records for normal
maintenance. Before a single new attempt to reserve, it rechecks
the caller's exact authorization and original deadline. Nothing
here touches an external provider or retries an expired task.

Rust 1.85.0 `sh ci/check.sh` exited zero on srv22075: format, strict
Clippy, 65 tests in 12 suites, and locked offline release. The
deterministic boundary regression kept the old slot before its
deadline, released it at the boundary, and showed the stale slot
cannot release a fresh reservation. Exact tested tasks source
`fc22c5d524c8bc3b16bf440f5bcc844a89d5d149`. No service, remote worker or live Terminal
app was activated.
