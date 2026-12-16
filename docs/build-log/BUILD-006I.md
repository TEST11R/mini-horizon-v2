# Build 6I: pinned SSDB process-crash recovery tests

Parent: `30beab66a51bb8f98ab59c8b8b7a95658952062d`.

The native storage script has an explicit `--crash` mode that additionally
runs four exact upstream tests. Each test stops only the disposable child it
creates. The script verifies each named test actually reports a pass; a stale
or misspelled filter that selects zero tests cannot pass. No ignored strace
or syscall-fault injection cases were enabled.

Rust 1.89.0, `sh ci/check-ssdb-storage.sh PATH_TO_EXACT_SSDB_SOURCE --crash`:
20 tests passed (16 existing file-backed fixtures plus four process-crash
tests). The four cover whole-transaction recovery and lock release, atomic
receipt publication through append and compaction, abort fencing, and no
partial restore destination after a simulated process crash. This uses the
exact byte-verified SSDB storage sources from 8cf908c and throwaway files.
It is not power-loss or physical-device qualification. V2's Rust 1.85
formatting, Clippy, 34 tests and release also remained green. No deployed
engine, gateway service or remote workforce changed.

Published: `95ea903187302c43c2c6821deb0f63f5675c6592`.
