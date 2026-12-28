# Native Auth qualification — 2026-12-28

AI work, NOT RELEASE, not independently reviewed by a human specialist.

- Exact private Arcum Auth 53c4c02fe4728c4f08ee721618b5a9ddc42cd5bb tree 8496ca4e56e0ef6658b4b2cd12b7d4f56ddfd262, core/switch subset 38 source blobs verified. 267 upstream registry archives checked. Upstream 1.89 cannot compile four if-let guards; exact isolated Rust 1.95 build unmodified passed 67 core and 3 switch tests.
- Canonical runtime lock retains all 76 original packages, checksums and versions; 290 total, 280 registry archives independently verified. The optional feature is tested with Rust 1.95. Existing default Rust 1.89 passes 15 tests (one opt-in native test ignored) and all-target strict Clippy.
- Actual native integration test: named member and PKCE resource-bound access token, exact Auth membership policy, correct session positive; wrong pin/tenant/router/Ship/subject/audience/scope, refresh token, midcheck binding disappearance, expiry, policy removal, actual token revocation denied. Reauthorizing the precise policy restored the still-current session before revocation.
- Feature suite 16 passed, one opt-in native SSDB test ignored; formatting, all-target strict adapter Clippy and optimized ARM64 release passed (4m53s). No private Auth source published.
- The adapter resolves session admission only, not execution authority. Actual installed Auth service, durable production session custody, browser login and full Gateway serving/recovery are unqualified. No live service changes.
