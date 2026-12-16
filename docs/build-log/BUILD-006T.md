# Build 6T — deny handoff after duplicate or unconfirmed audit writes

Baseline: `6109bd7d31059ee69f4405d698ecb0bad0b80b95`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

The live audit fixture reconstructs the adapter after restart and uses a
fresh request ID to insert at the previously committed intent row. The
service refuses the insert and the launch hook withholds the backend
callback. This exercises the durable row boundary independently of the
prior adapter's in-memory flag.

The fixture also commits a separate real SSDB intent and simulates losing
its acknowledgement at the audit boundary by discarding the successful
client result. The launch hook receives `Unconfirmed` and never calls
the backend. A read through the enrolled client after restart recovers the
intent with its exact verified manifest digest and authority revision.
That observation supplies audit evidence. Production restart reconciliation
still needs an authenticated allocation and outcome policy.

Local evidence: Rust 1.89.0 `sh ci/check-ssdb-service.sh PATH --live`
passed both upstream checks and both live fixtures. Rust 1.85.0
`sh ci/check.sh` passed formatting, Clippy, all 51 tests and locked release.
