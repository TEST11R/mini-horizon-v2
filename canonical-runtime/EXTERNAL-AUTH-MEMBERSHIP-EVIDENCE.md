# Canonical external Auth membership — 2026-12-28

AI work, NOT RELEASE, not independently reviewed by a human specialist.

Baseline deb342f5531a269711529ed3594038c4044bc3e1; canonical Auth service current-membership handler de2e064f2e18e7f7b73c000fdddc2278908b7500 (later active signer checkpoint 1854f124e6113ddf5cc96c6e634c7406dc3fbb03). Optional external-auth uses the existing trusted app/session custody and canonical identity interface, without a local Arcum Auth authority. Native imports preserve their original public API. It sends the exact current membership request to a provisioned HTTPS issuer with an explicitly supplied trust anchor; standard TLS verifies peer and hostname, uses explicit AWS-LC provider with post-quantum preference, no ambient proxy, redirects, admission retry or cached authority. Both exact policy and current custody are checked before result release. Bounded timeout/body and elapsed expiry fail closed. No new app listener or credential issuer.

ERA disposable verification:
- Rust 1.89 locked default 17 passed, one ignored; external 18 passed, one ignored, plus 2 HTTPS integration tests. Strict all-target Clippy and optimized release passed (job_0322124fdfd9).
- Rust 1.95 locked combined native-auth/external-auth optimized 18 passed, one ignored, plus 2 HTTPS and 2 original native tests. Strict no-deps Clippy and optimized release passed (job_9993f0a60ddc).
- Actual private loopback TLS fixture independently checked negotiated X25519MLKEM768, exact request, valid decision, denial, wrong local custody, HTTP refusal, redirect refusal, unknown CA and hostname refusal before bearer disclosure, oversized response, and elapsed expiry. Synthetic endpoint only; real deployed Auth TLS path remains unqualified.
- Previous ring-provider deprecation seen in strict checks was removed by selecting AWS-LC explicitly. Only ten required registry packages added to the lock; no existing package version changed. No production configuration, ports, owner keys or services changed.

External browser OIDC redemption and exact signed ID-token/current signer validation, actual installed canonical Auth service, trusted startup composition and production release remain open. This authorizes no execution effect or bypass of canonical AMF Guard.
