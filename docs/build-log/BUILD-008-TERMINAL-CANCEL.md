# Build 8: pinned Terminal workload cancellation and readback fences

Goal: use the actual pinned Terminal v1 `Workloads::cancel` interface
against a lab-native byte task and verify the exact reservation/result
stays scoped when a grant is withdrawn and when a deployment retires.

On srv22075, `sh ci/check-terminal-v4-client.sh "$tools/ci-dot-008b/pinned-terminal" --source-export`,
Rust 1.89.0, locked offline with Git stubbed, Terminal source pin
`a7563bd182940c294979f164f079b25e31c9add6`: exit 0, five selected
passed, zero failed, 13 unrelated filtered. Only the lab
`ci/fixtures/terminal_v4_client.rs` was changed and passed
`rustfmt +1.85.0 --edition 2021 --check` (tested blob `73f8cebd59d59ef42dc97e21f3ce203202623ffa`,
SHA-256 `001d968c35cb331c82ea3d9b0704ce49b605021ed134d1a002666e9ee1c27bd5`).

Its V2 core parent `13df2670133948b1073a5007826df41b8901f5c5` passed all 67 core Rust 1.85.0
tests, formatting, strict Clippy and locked release. The lab kept
one native slot, with four retained task records instead of three
to test cancellation in addition to exact, short preview and empty EOF.

A withdrawn fixture grant forbids cancel and readback. A restored
grant allows exact cancellation, drops the reservation, exposes no
cancelled bytes and rejects a late completion. Exact retirement
then rejects old completed readback while the fixture grant is on.
No product activation, real file system access, provider activation or
GitHub Actions run. Continue the actual Terminal pilot only through
authentic app enrollment, current Ship authority and trusted capture.
