# Build 8: fence same-app Terminal result ownership and replay

Two fixture members share the exact V2 app, evidence and resource
generation. Lab Terminal's adapter checks the current member grant
and the operation owner's grant revision before releasing a result
or cancelling work. It also uses a test-owned ledger to reject an
old request key before an independently granted member could obtain
the same app-scoped native ticket. Revoking or rotating the owner's
grant cannot deliver an old result or reuse its key. A new grant
can submit a fresh key; retiring the app still fences that receipt.

`sh ci/check-terminal-v4-client.sh "$tools/ci-dot-008b/pinned-terminal" --source-export --all-tests`
on srv22075, Rust 1.89.0, locked offline, Git stubbed, exact Terminal
source pin `a7563bd182940c294979f164f079b25e31c9add6`: 18 passed,
none filtered, exit 0. Tested `ci/fixtures/terminal_v4_client.rs` blob `6262363fd4996466818034c18f650ca441e87dc4`,
SHA-256 `ba643aa43587f8dd12f650ba75d9f1fd39a1a1897f632ef110b3879ac3a28d76`,
formatted with Rust 1.85.0. Core unchanged from the 69-test VPS pass.

The member model and ledger are test-only. Real Terminal owns
membership, delegation, target, permission, policy revision and
expiry checks, not the V2 Catalogue. This is not an observed leak or
evidence that a live pilot passed. Actual user authentication,
independent Ship authorization, legitimate capture and current grant
at result delivery remain separate product acceptance checks.
