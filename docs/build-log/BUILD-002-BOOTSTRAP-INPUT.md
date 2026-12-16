# Build 2: bound input before invoking the application verifier

Bootstrap register, replacement and current-app checking share an
input gate. Empty evidence and proof data larger than 64 KiB never
reach the configured verifier. Malformed manifest shape also fails
locally. Valid-shaped input still needs the configured authenticated
app verifier and an exact client/publisher match. The bound is not
transport framing; callers must limit requests before buffering.

On srv22075, Rust 1.85.0 `sh ci/check.sh` exited 0: formatting, strict
Clippy, 60 tests across 12 suites, and locked offline release passed.
The new counted-verifier regression covers duplicate and oversized
manifests, an operation-less requirement, empty/oversized evidence,
normal verification at the size boundary, and valid registration and
planning after denied requests. No Auth service call, Ship grant,
live provider, or production deployment took place.

Staged source blobs: `4f16494b2f4a7f9214b073267bf97b3fb530bc29` (`src/bootstrap.rs`) and
`97bfc674082f8689df1c95599b5d1f37fde47b44` (`tests/bootstrap.rs`).
