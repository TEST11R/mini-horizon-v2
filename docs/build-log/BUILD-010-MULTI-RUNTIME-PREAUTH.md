# Build 010 — Multi-runtime Client App Template and pre-auth configuration

**Branch:** implementation/continuous-build
**Base commit:** 43607d42d51ed4cb6c6b5b2d52c97018837b2cef
**Host verification:** ERA VPS, aarch64, Rust 1.85.0 / Cargo 1.85.0 / Python 3.12
**Result:** Implementation and local validation passed. No service deployment.

## Objective

Make the V2-owned Client App Template usable as a common starting point for existing Rust and Python client applications, including Terminal V4's pre-auth configuration needs, without claiming a Python V2 transport that does not yet exist.

## Implementation

- Refactored the V2 template into common files plus Rust and Python runtime-specific scaffolds.
- Added generator selection through --runtime rust|python and an --app-id override so an existing enrolled product can preserve its verified stable app ID.
- Added a shared client.config.toml pre-auth contract for API/service origins, independent Operations/Administration origins, separate tenant/platform identity realms, OIDC issuer/client/resource audience/callback/scopes, local-account fallback, cookie namespaces and tenant-binding policy.
- Added a Python 3.12 standard-library configuration loader that validates URL schemes, development-only loopback HTTP, distinct auth realms and cookies, OIDC audience separation, immutable sub claim use, Secure/HttpOnly/SameSite cookie policies, bounded OIDC state-cookie TTL, S256 PKCE, nonce requirement and secret-free public config.
- Added environment aliases for the existing Terminal settings: ARCUM_ENV, ARCUM_API_URL, ARCUM_MCP_URL, ARCUM_OPERATIONS_ORIGIN / ARCUM_PUBLIC_URL, ARCUM_ADMIN_ORIGIN, ARCUM_OIDC_ISSUER, ARCUM_OIDC_CLIENT_ID, ARCUM_OAUTH_AUDIENCE and ARCUM_LOCAL_AUTH_ENABLED.
- The Python starter exposes a trusted injected-client protocol boundary but does not claim a qualified Python SDK/network transport or arbitrary capability invocation.
- Updated the client-template docs, quickstart, universal platform directive, roadmap and continuous builder mandate.

## Verification

- Python generator/loader source py_compile passed.
- tools/test_client_app_template.py: 8 tests passed, including Rust generated-project lock/check/test, Python generation/compile/config tests, stable app-ID preservation, revision pin validation, unsafe path rejection and overwrite protection.
- The generated Python project runs seven pre-auth config tests, including a Terminal-like environment mapping for separate tenant OIDC and platform local-account realms, production cookie/state validation and secret-free config.
- Full sh ci/check.sh passed on the pinned Rust 1.85.0 toolchain: format, strict Clippy, 106 Rust tests, eight generator tests and optimized release build.
- git diff --check passed.

## Explicit limitations

This is not a complete multi-language runtime. The Python client still needs a qualified V2 client adapter/transport and typed capability invocation. The config loader does not implement authentication; each app's auth adapter must perform OIDC discovery/JWKS validation, exact issuer/audience/signature/nonce/state/PKCE checks, subject binding, sessions, logout and revocation. The platform local-account realm requires the app's existing first-party account authority and security controls.

No provider was activated, no external IdP configured, no T4 production configuration changed and no live deployment or two-VPS integration was performed.
