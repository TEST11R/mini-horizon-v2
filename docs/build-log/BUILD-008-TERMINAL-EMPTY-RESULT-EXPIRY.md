# Build 8: Terminal signed empty-result delivery expiry

Base `cb1453137ca37c8a9f8ca3aeb0f9fb51b459f0f9`. One fixture changed: `ci/fixtures/terminal_verified_capture.rs` exact Git blob `84c5aa24ab7d48a9ae181097154fbe2dd92e3562` and SHA256 `458e74cdfc9e93172b59b9b36ef11f22285bad78b495f6ea42aababd7d57d40c`.

The pinned Terminal read fixture distinguishes a queued result from a successful signed zero-byte preview. After the preview's delivery deadline, the task is still complete at the same event revision with no new events, but the read returns `TaskError::Deadline`. The test does not submit another operation; the event cursor is not a freshness check.

On srv22075, locked/offline Rust 1.89.0 `sh ci/check-terminal-read-evidence.sh <pinned-terminal-source> --all-modes` ran with Git disabled, verified 21 pinned files, and exited 0. Two selected signed-read tests passed in each of the default in-memory and connector file-observation modes. Production source and browser behavior are unchanged; no live enrollment or persistent closure was tested.

VPS stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-terminal-empty-cursor-expiry`, exact minimized run logs `.build-tools/ci-dot-terminal-empty-cursor-minimal/{output,exit}`. The two named tests were `terminal_signed_exact_reply_enters_native_custody_only_for_its_current_dispatch` and `terminal_signed_short_and_empty_replies_are_previews_without_eof_claim`; only the latter adds the expiry scenario. The connector mode marks its nested fail-stop helper ignored by the top-level harness, unchanged. This does not invalidate bytes already delivered before expiry.
