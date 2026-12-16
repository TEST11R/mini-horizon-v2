# Build 6U — audit and supervise one isolated child through live SSDB

Baseline: `461f8e5c3eb5e4d0a3c78b23035b5b3996fa72c0`.
Pinned SSDB: `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.

`sh ci/check-ssdb-service.sh PATH --provider-live` runs the independent
live SSDB checks, then explicitly runs a combined Linux lab test. It signs
and stages the checked-in static fixture, obtains acknowledgement for its
exact intent through the enrolled SSDB client, and passes the sealed
descriptor from the same launch handoff to the existing strict Bubblewrap
lab launcher. The package supervisor checks the kernel peer and completes
the health exchange. The pinned service is then restarted, and the intent
and the separately written health-and-exit outcome are verified by
enrolled reads.

The ordinary `--live` option continues to exercise only the two service
fixtures. The combined probe shares the existing lab subprocess and peer
acceptance helpers. It uses synthetic launch authority and provider bytes
compiled from the checked-in fixture. It opens no production routes.

Local evidence with Rust 1.89.0 and Bubblewrap 0.12.0: `--provider-live`
passed both upstream SSDB checks, both standalone live fixtures and the
combined isolated launch test. Rust 1.85.0 passed `sh ci/check.sh`
(format, Clippy, 51 tests and locked release), the separate and combined
provider probes, and byte-identical release builds.
