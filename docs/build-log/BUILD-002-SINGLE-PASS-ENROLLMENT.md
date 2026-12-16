# Build 2: one verification for initial enrollment and receipt

The local catalogue can return the exact identity, manifest version
and initial deployment revision from the successful registration,
without presenting the same proof a second time to read it back.
Existing registration API remains compatible. A later view still
requires current verification; no receipt is an authentication or
authorization token. The registry's initial revision is shared
rather than separately hardcoded in the receipt.

On srv22075, Rust 1.85.0 `sh ci/check.sh` exited zero: formatting,
strict Clippy, 64 tests across 12 suites and locked offline release.
`enrollment_receipt_does_not_resubmit_single_use_proof` passed with an
inert counted verifier that denies resubmission and a later fresh
authorized read. This validates the local core contract, not a new
Arcum Auth implementation, production Terminal enrollment, or reveal
of any credentials.
