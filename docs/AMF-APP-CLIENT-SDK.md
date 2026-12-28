# V2 application-facing AMF SDK

AI work, NOT RELEASE, not independently reviewed by a human specialist.

This interface is owned by Mini Horizon V2. App templates consume the typed
contracts and the existing LocalClient, never canonical mh-amf internals,
the publisher authority, the Guard's database, raw issuer credentials, or
host execution drivers. Terminal V4 is one client, not the owner of the
platform.

## Developer flow

1. The trusted platform projects its authenticated current catalogue using
   the existing AmfAdapter and LocalRuntime.project_amf. Projection registers
   metadata only; provider qualification and enabling are separate.
2. The embedding supplies an authenticated, scoped ClientAmfPort and the
   existing verified LocalClient. discover_amf returns the exact app identity,
   deployment revision, tenant/router catalogue pin, services and projection
   IDs. The SDK recomputes projection IDs with the same canonical derivation
   used by the registry. Wrong app, tenant, revision, provider or operation
   projections are not adopted.
3. Declare exact returned capability and operation IDs in the signed app
   manifest. plan_amf validates the current catalogue and returns a workflow
   proposal only; it neither grants nor invokes any step.
4. invoke_amf binds the exact declared operation via the existing current
   V2 operation authority, verifies the selected provider and scoped binding,
   then passes the request to the trusted transport. The real transport must
   independently authenticate the app/session, check current signed metadata,
   canonical AMF Guard, one-use nonce and independent destination effect grant.
   The SDK provides no fallback execution and cannot manufacture a caller.
5. Prior to disclosure the SDK revalidates the current local binding and
   catalogue; uncertain or stale outcomes are withheld and are not retried.

The V2 Rust template exposes the three SDK methods. This does not implement
a standalone authenticated external client transport for every future product;
the existing platform embedding owns that transport and router mapping.
The current canonical live-identity work remains a Terminal V4 first-client
binding, not generic multi-app production qualification.

## Actual validation

Baseline af7842368fb62d47cfbfa83829db6373bf803009. On ARM64 Rust 1.85.0 the
complete pinned ci/check.sh passed: formatting, strict all-feature/all-target
Clippy, 127 Rust tests, eight Python template generator tests (generated
Rust checks and tests included), optimized release. The new actual SDK test
uses LocalRuntime projection/registration/qualification and the existing
AmfAdapter over independent synthetic Guard and effect implementations.
It proves plan-only behavior, unqualified binding refusal, one authorized
invocation, Guard revocation refusal, stale/cross-app/forged projection
refusal, and withholding after binding or catalogue becomes stale.
Canonical-runtime Rust 1.89 external-auth regression passed 21 tests,
one opt-in ignored, strict release Clippy after the final shared
projection-derivation refactor; no canonical behavior weakened.
No production service or GitHub Actions used.
