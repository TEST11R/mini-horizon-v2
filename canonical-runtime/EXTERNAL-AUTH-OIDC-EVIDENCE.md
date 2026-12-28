# External canonical OIDC login custody — 2026-12-28

AI work, NOT RELEASE, not independently reviewed by a human specialist.

Baseline 675eff8d9a981b2abbf27035fee56f4ef0601f1e, canonical Auth current membership and active JWKS contract 1854f124e6113ddf5cc96c6e634c7406dc3fbb03. One shared existing browser state/nonce/PKCE verifier and current opaque session custody; native API reexport unchanged. External redemption uses the exact canonical HTTPS token endpoint, no ambient proxy, redirects, credential exposure, cache or automatic retry. Verify fresh canonical JWKS, explicit active EdDSA signer or exact current canonical ES256 public key; reject stale signer, duplicates, bad signature, unknown fields, issuer/audience/nonce/subject/expiry mismatch. Exact current membership before session publication; cap by signed ID lifetime and custody. Local removal on logout even when remote outcome is unknown. No independent identity issuer or execution authorization.

ERA disposable ARM64 evidence:
- Rust 1.89 default17/one ignored; external18/one ignored plus 2 actual HTTPS membership tests and one actual HTTPS OIDC fixture covering sixteen cases, strict Clippy and optimized release passed (job_eb1a204d2fb8).
- Rust 1.95 combined native/external optimized18/one ignored + 2 HTTPS membership + 1 HTTPS OIDC + 2 existing native tests, strict no-deps Clippy and optimized release passed (job_db3ae316d2b8).
- Real private TLS fixture independently checked hybrid X25519MLKEM768 and exact request sequence/one-shot PKCE challenge. Synthetic signed EdDSA/ES256 positive; stale, wrong nonce, altered signature, bound token, wrong resource, wrong issuer/audience/subject, expired ID, missing active metadata, duplicate key, shorter ID expiry, uncertain logout and live membership denial. Wrong state/browser did not consume the pending correct login; replay failed without another request. No raw token returned to app. Only one existing p256 package made a direct optional lock dependency; no version updates.
- Earlier compile/format issues and one leftover native unused import corrected, all final checks passed.

This is real HTTPS client and signed synthetic authority fixture qualification, not actual installed Auth service or browser login. The canonical HTTP handler and active signer readback are independently built/tested; a trusted deployed HTTPS issuer and exact Zero startup/browser Ship/Pilot custody composition remain open. No production service, owner keys, or port changed.

Follow-on local owner custody readback: returns only the bound Principal, never access material or admission. All sixteen external login cases rechecked the exact clamped principal; external strict Clippy passed (job_aa190861d3cf).
