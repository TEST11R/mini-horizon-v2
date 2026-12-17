# Builds 2, 5 and 8 — deployment pins and exact recovery evidence

Source 86661d8a8ed81eb3ba9ac324d88be28be534d09e on implementation/continuous-build, based on da91d627c09ea441a1b445a531f9144e23a7959d.

## What changed

- LocalRuntime::inspect_pinned_deployment authenticates the supplied evidence, then compares the complete current RegistrationView before returning a deployment plan. The caller must establish the expected record's provenance. Regression coverage includes the same manifest reinstalled at a new revision, another proof, a different fingerprint and an updated pin while operation access is disabled.
- The Terminal fixture checks an incorrect revision before using its local enrollment receipt. It still obtains an exact resource binding separately. The exact-read case holds a second local reservation using the same verified capture. Qualification withdrawal releases that reservation, makes the completion stale and blocks further retrieval. It cannot retract bytes previously delivered.
- Recovery rejects an all-zero dispatch digest even when a current row, commit and closure agree on it. This matches queued witness validation. A missing digest cannot support a terminal update.

## Verification

- Rust 1.85.0 `sh ci/check.sh` exited 0. Formatting, strict Clippy, all 89 tests across 12 suites and the locked offline optimized build passed.
- Rust 1.89.0 `sh ci/check-terminal-read-evidence.sh "$PINNED_TERMINAL" --all-modes` exited 0. Verified 21 files. Both modes passed both selected tests. Connector mode reported one unused Unsupported variant warning and one ignored nonce helper invoked separately. An earlier compile exhausted temporary disk space. The completed run used a dedicated temporary directory.

Disposable local checks, with the production Rust files matched by Git blob to the VPS run, used the commands below.

- Rust 1.89.0 `sh ci/check-ssdb-ordered-local.sh "$PINNED_SSDB"` exited 0. Verified 190 pinned files and passed all three selected tests for append binding, membership after reconnect and revocation, and signed ordered witness handling. This is file-only storage.
- Rust 1.85.0 `sh ci/check-reproducible.sh` exited 0. Two clean locked offline builds matched byte for byte. SHA-256 for libmini_horizon_v2.rlib was `595f6a3e61f87fb2ec5b8d8322d5ff4959dfee35409c9cb43a9a8994d8fe4a26`. For examples/provider_peer_lab it was `d88aa8623c61ea6990f2c8a3d9e30f7c60edfc5fb3801a7f6fc460a56b8c008d`. No provider example was launched. No GitHub Actions result was used.

## Open gates

Use the [pilot and release checklist](../checkpoints/V2-PILOT-AND-RELEASE-ACCEPTANCE.md). The receipt in this test is local. The installed Auth client, verified publisher, signed Terminal artifact and exact tenant deployment still need an authoritative association. Obtain the separately verified current Ship/member/device grant and a qualified cross-host route with an independent observer for each dispatch. Service restore, stale denial, strict isolation, live FileRead and production acceptance remain open. Do not redispatch an uncertain operation.
