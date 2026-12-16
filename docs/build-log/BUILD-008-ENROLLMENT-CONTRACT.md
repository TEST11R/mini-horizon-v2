# Build 8: pinned Terminal Enrollment API lab

The local catalogue receipt is now exercised through the actual
pinned Terminal v1 `Enrollment` trait. A wrong-app claim is rejected,
the exact lab app receives its own catalogued publisher/version and
initial deployment revision, and re-registering is rejected.
Catalogue receipt does not enable the Mini Horizon selector or
supply a binding for the request.

All four selected contract tests passed on srv22075 (11 unrelated
tests filtered). Rust 1.89.0, locked offline and Git stubbed; existing
three-file source export `a7563bd182940c294979f164f079b25e31c9add6`.
Fixture rustfmt passed, exact tested blob `b256078b79c81fa7f43efff1d392faff6140698a`.
The pinned upstream trait and the synthetic lab claim must not be
conflated: no real authentication service, signed product claim,
live Terminal Ship authority, provider, or deployment was tested.
The core independently passed 64 tests on the preceding unchanged
Rust source.
