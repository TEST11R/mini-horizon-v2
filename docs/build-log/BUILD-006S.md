# Build 6S — exercise the launch audit hook through pinned SSDB

Baseline: `9f14ad71db64eeb09b115f518c9a135c0d10d50d`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The service check now links the actual Mini Horizon library into the
integration test. It builds Mini Horizon and the pinned SSDB service
under their respective locks, with no SSDB dependency in the Mini
Horizon runtime.

The live audit fixture stages a signed inert artifact and exercises
`with_authorized_image` with a lab-only authority and an enrolled SSDB
audit adapter. The adapter submits the intent for the exact tenant,
host, installation, verified manifest digest and authority revision.
It returns the intent identity only after the client acknowledges the
insert. A second handoff through the same single-attempt adapter is
refused. The callback checks the accepted approval and receives the audit
identity. It starts no provider.

The service restart test reads the exact intent back, confirms the
outcome remains absent, and verifies a later explicit outcome persists
separately. The fixture's row allocation, authority, event format and
single-attempt guard are laboratory wiring. Production allocation,
canonical schemas, ambiguous-write reconciliation and independent
launch outcome evidence remain open.

Local evidence: Rust 1.89.0 `sh ci/check-ssdb-service.sh PATH --live`
passed both upstream checks and both live fixtures. Rust 1.85.0
`sh ci/check.sh` passed formatting, Clippy, all 51 tests and locked release.
