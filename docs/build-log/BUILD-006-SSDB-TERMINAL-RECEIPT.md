# Build 6: compile the SSDB terminal receipt boundary fixture

The authenticated client exposes a generic commit generation. The
fixture makes a disposable terminal metadata CAS, reads the terminal
row separately, then asserts recovery refuses confirmation without
an authenticated receipt for the exact write. The setup stubs prior
dispatch and independent closure to isolate the storage boundary.
It never constructs a receipt from the generic commit response.

Fixture formatted on srv22075 with Rust 1.85.0 rustfmt (2024 edition).
The exact staged fixture blob `d7f9694db81398c7600b1c1fb4d6bfe5115961de` was
compiled in the permitted disposable cloud fallback against the
checked canonical 190-file SSDB source pin
`8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`, Rust 1.89.0 and Git
stubbed to fail. `sh ci/check-ssdb-service.sh PATH_TO_EXACT_SSDB_SOURCE`
exited zero, canonical desk and guardian built, and
`libssdb_frames_and_proofs_match_the_engine` plus
`typed_payload_fixtures_decode_without_server_encoder` passed.
`--list` confirmed the new case in the built executable. No new
live test ran and no service started. No claim of protected writes,
durability, launch isolation, or Terminal V4 enrollment follows.

Next run the opt-in case on an authorized disposable socket-capable
host with exact source. A separate strict-provider run requires the
unchanged isolation preflight.
