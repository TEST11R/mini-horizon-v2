# Build 8: prove exact signed V2 receipt through pinned Terminal Enrollment

A pinned Terminal v1 Enrollment fixture presents a real Ed25519
signature over a fixture-specific domain, the scoped tenant and the
V2 fingerprint. Validation fails for a signature belonging to
another tenant and for an unchanged-version manifest altered after
signing. The receipt returns the verified exact content fingerprint.
Registration alone still cannot bind an operation, and the
production selector remains unqualified.

`sh ci/check-terminal-v4-client.sh "$tools/ci-dot-008b/pinned-terminal" --source-export --all-tests`
on srv22075, Rust 1.89.0, locked offline, Git stubbed, exact Terminal
source `a7563bd182940c294979f164f079b25e31c9add6`: all 18
passed, none filtered, exit 0. The V2 core `c8d6add1e6efe2f1d76de45cbb060f4e0927958c`
passed 69 Rust 1.85.0 tests, formatting, strict Clippy and release.
Only `ci/fixtures/terminal_v4_client.rs`, blob `0ea4aefa26e02000f1a1ea0f5a78564e683cc698`, SHA-256
`6bf19d3eaeec51b02ffc9a3ad8f6d7fa2d86372e30a6bbf3608e9acc04eb024e`
changed and passed fixture formatting. No live Auth endpoint or
Terminal operation was exercised.

For the pilot, bind trusted, current Arcum Auth sender evidence,
publisher/app policy and the same manifest separately from a current
Terminal member or delegation grant. Verify two members of the
same app deployment and device cannot exchange result ownership or
reuse an old request after revocation. Do not enroll people in
Horizon’s application catalogue.
