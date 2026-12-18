# Build 009 — V2-owned Client App Template

**Branch:** implementation/continuous-build
**Base commit:** 3a0ee606cd1f55d8fe9ab99234e93e66b12958f6
**Host verification:** ERA VPS, aarch64, Rust 1.85.0 / Cargo 1.85.0
**Result:** Local implementation and validation passed. No deployment or live service changes.

## Objective

Create the reusable client application starter inside Mini Horizon V2 itself. Every new application should begin from this V2-owned template, receive an independent identity and app-owned project space, and consume reusable platform abilities through V2 contracts. Terminal V4 is the first real client used to validate the template; it does not own or fork the template.

## Implementation

- Added templates/client-app/ with a Rust client shell, product-specific extension point, local app descriptor and developer guide.
- Added tools/create_client_app.py. It validates app name, kebab-case slug, publisher ID and stable version; generates six files; pins the SDK to an exact V2 Git revision by default; offers an explicit local path mode for development; and refuses to overwrite a non-empty destination or generate inside the V2 repository.
- The generated client uses the current actual LocalClient API for compatibility planning and exact operation binding. It does not construct trusted runtime authorities.
- Added CLIENT-APP-TEMPLATE.md and CAPABILITY-ACQUISITION.md to define common template ownership and the platform-owned missing-capability proposal lifecycle.
- Updated the root README, client quickstart, universal platform directive, roadmap and continuous builder directive.
- Added generated-template checks to ci/check.sh.
- Updated Terminal V4's integration directive to say that the template belongs to Mini Horizon V2 and Terminal is only its first real pilot.

## Verification

Commands executed in the clean temporary checkout on ERA:

1. python3 -m py_compile tools/create_client_app.py tools/test_client_app_template.py — passed.
2. python3 tools/test_client_app_template.py — 5 tests passed. Coverage includes successful generation, placeholder resolution, pinned Git revision text, invalid slug rejection, refusal to overwrite a non-empty output, refusal to generate inside the V2 checkout, and generated project lockfile/check/test.
3. sh ci/check.sh — exit 0. The script ran the pinned-toolchain check, cargo fmt --all -- --check, strict Clippy with warnings denied, cargo test --locked --offline --all-targets --all-features, the four Python template tests, and cargo build --locked --offline --release.
4. The V2 Rust test targets reported 106 passing test functions across library, integration and example targets. The generated client was independently checked and its tests passed against the local V2 checkout.

## Explicit limitations

This is a starter and generator, not a complete application hosting runtime. The current V2 crate exposes in-process Rust APIs. The template does not claim a standalone daemon or network client transport, arbitrary typed invocation for all provider operations, durable application registration, or an end-to-end persisted capability proposal/review/build/release pipeline.

The capability acquisition document specifies the intended path but does not mark it implemented: report the gap, authenticate and review a proposal, deduplicate, define the contract, build and qualify a provider, register/enable it under policy, and separately authorize exact app/tenant operations. Registry presence or provider registration is never a grant. Authorization denial is not treated as a capability gap.

No VPS service was installed or restarted, no production deployment was performed, no provider was activated, and no live two-VPS Terminal pilot was claimed.
