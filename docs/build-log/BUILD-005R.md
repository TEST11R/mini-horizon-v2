# Build 5R — expire the provider handoff across all pre-spawn checks

Parent: `9ee0627fb5aa84cc2792cf33a84610e7e56c56eb`.

The trusted launch scope now carries an absolute monotonic deadline.
Publisher verification, authority evaluation, non-executable sealed-image
custody, and the durable audit acknowledgment share one budget. If a
callback returns too late, the backend receives no descriptor and is not
called. An acknowledged intent remains identified for reconciliation; it
does not stand for a spawned child. This does not preempt slow callbacks
or replace the backend's isolation and timely-start obligations.

Fresh local verification of all 133 parent blobs and Rust 1.85.0
`sh -x ci/check.sh` passed (51 baseline tests). The change passed the same
gate with 52 tests, including expired-at-entry, delayed first authority,
delayed audit and delayed final authority. No provider was spawned.
The unchanged local strict isolation probe could not create its loopback
network configuration (`Operation not permitted`); no host policy was
changed and no live combined pass is claimed.

Rust 1.89.0 separately checked all 190 pinned SSDB source blobs, built
the canonical desk and guardian, passed both upstream wire/parity
checks, and compiled the V2 combined integration fixture against
`fcd2b69f2f1e1efea1827e585cdf6a4def1f7f76` using
`sh ci/check-ssdb-service.sh PATH` (without live flags). In this sandbox,
even creating an AF_UNIX listener is denied, in addition to the strict
Bubblewrap failure. The enrolled service and combined cases were not run
here.
