# Offline integrated gate — 3a558550

Tested source: `3a558550122db4b7785e4cc2f8b40ac324b0503b` on `implementation/continuous-build`.
Linux, Rust and Cargo 1.85.0, pinned dependencies, networking disabled for
Cargo. Verified 41 Git blob identities for the sources, lock, configuration,
fixtures and gate scripts before running the stock gate.

- `sh -x ci/check.sh`: formatting and strict all-target/all-feature Clippy
  passed; 104 Rust tests passed across 16 suites, none failed or skipped;
  the locked offline optimized release build passed.
- Exact SDK preflight: six offline tests passed, including refusal of an
  unsupported host-service target. The verified source SDK is not a
  standalone service package.
- Build-input manifest SHA-256:
  `7f2fa13266ac0525cddbca68f49dd41d614fe36dbc6ccc8850a00a83742a309d`.
- Stock gate log SHA-256:
  `4d0132906c47ea53e323c28a1d2ce77eac187733facd6f28607ff8038cdf828d`.
- SDK preflight log SHA-256:
  `9623837eb1e23374dacf407c478cc7f14724590cc868d375a5a90760ed40852a`.
- Optimized Rust library SHA-256:
  `a881477b6b7447a42402acd8cbdb3b4ecac949ae100134e5e03eba46b1c94d65`.

This qualifies the offline build at the source revision above. It does not
qualify a signed standalone V2 host package, live Auth/SSDB integration,
READY, enrollment, cross-server FileRead, or deployment. Terminal V4 is
an application client; neither Terminal V4 nor Horizon V1 is a dependency of
this V2 build. The reviewed isolated Terminal app association is a separate
piece of evidence, not a live native-host release.
