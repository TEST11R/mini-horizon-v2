# Build 6W — verify isolated child exit after abrupt launcher loss

Baseline: `5c31cc24b0ddc96794d4dba50e745074dd57093d`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The opt-in live SSDB and Bubblewrap suite now covers both orderly closure
and abrupt termination of its own launcher. The abnormal test waits for
the authenticated health reply, confirms the child remains alive, and
kills the launcher with the health channel still open. The test requires
exit readiness on the child's pidfd within two seconds. It then writes a
distinct abnormal outcome and verifies that outcome over the live enrolled
SSDB service after restart.

Local evidence: Rust 1.89.0 and Bubblewrap 0.12.0 passed
`sh ci/check-ssdb-service.sh PATH --provider-live`, including two upstream
checks, two standalone service tests and both isolated launch cases.
Rust 1.85.0 passed `sh ci/check.sh` with formatting, Clippy, 51 tests
and locked release. The test kills only the disposable launcher it owns.
Production outcome reconciliation and process custody remain open.
