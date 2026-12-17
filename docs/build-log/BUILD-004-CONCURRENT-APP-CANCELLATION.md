# Build 4: concurrent app cancellation

Base `491497b5e04d5725129c2d659195c13d1039d9aa`. Test-only change: `tests/local_runtime.rs` Git blob `2cfba2cdaad274bf93cd216f2331d479070a2193`, SHA256 `0ba3a980c7985ad6f4a8829eb35a20b16316c99a85e6f9f05841418c5f8de02a`.

Two independently authorized fixture apps held overlapping reservations on one native provider using the same app-local request key. The first could not cancel the second. Cancelling its own task released only its reservation and fenced its late completion; the other reservation stayed active and the second task completed with `41`.

Rust 1.85.0 `sh ci/check.sh` on srv22075, locked/offline and Git disabled: formatting, strict Clippy, 79 tests across 12 suites, optimized release and exit 0. This is a local concurrency and scope regression, not second-product onboarding or a remote worker test. Selected regression: `one_app_cancellation_leaves_the_other_running_native_reservation_intact`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-overlapping-app-cancellation`, logs `.build-tools/ci-dot-overlapping-app-cancellation/{output,exit}`. Production source is unchanged.
