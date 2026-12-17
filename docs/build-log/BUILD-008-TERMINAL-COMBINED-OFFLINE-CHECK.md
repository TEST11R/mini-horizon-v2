# Build 8: combined default and disk-observation Terminal evidence

`sh ci/check-terminal-read-evidence.sh PATH_TO_PINNED_TERMINAL --all-modes`
verifies the pinned Terminal domain, uses one locked offline V2 build and
one private input workspace, and then compiles and runs both test modes.
The default case runs before the connector metadata helper is copied,
and the latter still checks the exact connector source fingerprint.
The two exact cases must pass in each mode, with distinct phase headings.

The original individual modes and strict pins are unchanged. The shared
build does not replace the independent two-tree reproducibility check,
and no connector process is launched. Test results: srv22075,
Rust 1.89.0 locked offline with Git disabled. Logs:
`.build-tools/ci-dot-terminal-combined-read-check/{output,exit}`.
