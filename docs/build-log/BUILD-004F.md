# Build 4F: fence in-flight native attempts against cancellation

Parent: `95ea903187302c43c2c6821deb0f63f5675c6592`.

Follow-up hardening to the local native task slice. Reserving the native host
and publishing a result are separate steps. A started task holds one local
reservation and an opaque runtime-scoped attempt. Cancelling running work
releases the slot exactly once; the late original token and duplicate
completion cannot publish a result. The queue does not retry tasks or permit
a caller to supply a result. Collection releases expired native reservations.
Fresh app/binding/operation authorization still gates access and completion.

Local Rust 1.85.0 `sh -x ci/check.sh` passed formatting, Clippy with warnings
denied, 34 tests (zero failed/ignored) and release. The extended native-queue
regression observed a running task, saturated a second attempt, cancelled
the first, then proved its late completion failed while the second completed
with the correct result. No external execution, production authority, or
persistent task engine was enabled.

Published: `cd3f026328bd9e84ff2da8f391734eada5d5e41d`.
