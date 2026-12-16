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

## Fresh core reproducibility

On srv22075, `sh ci/check-reproducible.sh` exited zero with Rust 1.85.0.
Two fresh, offline, locked normal core release builds at different
path depths were compared byte for byte. Both build paths matched:

- Core library: `657593a1058ff5f51ccd1fa4a13a30d2e35270f606352766c01099b46c8bd1e9`.
- Lab example: `378591ffb2142a242f1f167cb4bbacfcc718eea07d5ef348b54c3e066ac370ba`.

This is core reproducibility for 072120d, not execution of the SSDB
fixture or qualification of an installer or provider.

## Live fixture pathname preflight

The new preflight runs only for explicit live modes. It measures the
longest planned Linux socket path in filesystem bytes against 107.
The three Python cases passed on srv22075 (at/over boundary,
multibyte input and absolute temp path), as did shell syntax.
Both actual live entry points refused a hypothetical 121-byte path
before touching the missing input; no socket, service or provider
was started. A short data-volume path passed the check. No new Rust
source changed in this harness-only batch.
