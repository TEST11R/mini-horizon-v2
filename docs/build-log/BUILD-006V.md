# Build 6V — check the isolated child's exit before recording its outcome

Baseline: `138bf43b42d8c209e883d608ababf0139d48091f`.

The shared test launcher opens a Linux pidfd for the child identified by
Bubblewrap while the checked-in fixture is alive. The same numeric PID
is used for kernel peer authentication. The combined live audit test
checks that the pidfd is still quiet after a healthy reply. After the
supervisor closes the channel, it requires both successful Bubblewrap
completion and exit readiness on that child pidfd before inserting the
health-and-exit outcome. The enrolled client still verifies the outcome
after restarting the pinned SSDB service.

This is disposable laboratory evidence. It depends on the controlled
fixture keeping its connection open until the supervisor closes it.
A production launcher still needs process custody from spawn and a
qualified reconciliation path after losing supervision.

Local evidence: with Rust 1.89.0 and Bubblewrap 0.12.0,
`sh ci/check-ssdb-service.sh PATH --provider-live` passed both upstream
checks, both standalone service fixtures and the combined audit,
isolation and exit probe. Rust 1.85.0 passed `sh ci/check.sh` (format,
Clippy, 51 tests and locked release), both standalone provider
preflights, the combined provider probe and repeatable release builds.
