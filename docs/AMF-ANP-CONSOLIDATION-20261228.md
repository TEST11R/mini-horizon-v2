# AMF SDK and ANP draft custody consolidation

AI work, NOT RELEASE, not independently reviewed by a human specialist.

This merges exact V2 app-client SDK 31e7b0e42f2649fa1909b24b89119fe6e0d7bd28
with Codex ANP reciprocal control, canonical peer installation and
authenticated host checkpoint branch head
19a3ed2aca69c750ad0cbd34e0c1af22a97b5f21, preserving both histories.
The ANP branch retains independent peer and master authority scopes,
authenticated admission and replay floor/witness contract, and disk-backed
fixture restart/revocation proof. No production ANP activation or native
hardware anti-rollback is asserted.

Actual independent ARM64 ERA Rust 1.89 local merged ANP all-feature optimized
tests passed 7/7, and strict all-feature/all-target release Clippy passed
(job 0e0622c42e0e). The V2 SDK root pinned Rust 1.85 complete suite and
external canonical runtime tests passed its parent; ANP is a separate
workspace and this merge has no V2 root source changes. The actual native
host authenticated durable checkpoint implementation and production G1–G6
remain open. ANP_READY stays false.
