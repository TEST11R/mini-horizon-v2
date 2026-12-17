# Build 6: restore an authenticated earlier snapshot without requeue

The disk-only lab exports an actual authenticated SSDB recovery point at
a pinned generation using separate backup custody. It later observes a
real signed ordered dispatch witness at the live fixture location. An
incorrect restored generation is refused without publishing an output.
The verified older snapshot opens with a fresh epoch and new key, not
the old ones. Its actual queued record and previous signed rows are
readable; the later signed row is not in that point. Even a genuinely
missing later record does not authorize a fresh attempt in the restored
epoch. The original fixture keeps its more recent generation.

This is a disposable encrypted-file restore, not production SSDB service,
client re-enrollment, external side-effect recovery or independent closure.
Rust 1.89.0, locked offline, Git disabled. Three selected tests passed
from the 190-file SSDB pin in disposable Dot Cloud. Evidence:
`v2-resume/0118-before-claim-backup-v2/{output,exit}`.

## Separate reproducibility evidence

Exact earlier published V2 core at `9e21e8652168425add1ff26f00826218795c405f`
reproduced on srv22075 with `sh ci/check-reproducible.sh`, Rust 1.85.0,
locked offline. Two clean source/target directories matched both outputs:

- Library SHA256 `9f000ced400011fbbb9e0a972336563dd367bfaea83ef6633372beec0e7b2dad`
- Compiled example SHA256 `1c408f7114b51a4a47c44070aeff395351f0039a843b05b648b1d8075f35a936`

The example was not executed. These hashes apply to that earlier core,
not to the subsequent witness-read API change. Evidence:
`.build-tools/ci-dot-recovery-late-reproducible-v3/{output,exit}`.
