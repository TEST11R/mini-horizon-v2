# Canonical native Arcum Auth session binding

AI work, NOT RELEASE, not independently reviewed by a human specialist.

## Build

The optional `native-auth` feature pins canonical Arcum Auth at
`53c4c02fe4728c4f08ee721618b5a9ddc42cd5bb`. This revision uses if-let match
guards, stabilized in [Rust 1.95](https://blog.rust-lang.org/2026/04/16/Rust-1.95.0/).
Use Rust 1.95 for the feature; ordinary canonical runtime remains compatible
with the existing 1.89 build. Authorized access to the private pinned
repository is required; no Auth source is vendored into this repository.

```sh
cargo +1.95.0 test --locked --features native-auth
cargo +1.95.0 build --locked --features native-auth --release
```

## Trusted composition

- Construct `NativeAuthIdentity` from the existing canonical `Authority` and
  platform's current login/Ship membership lookup; this adapter does not
  bootstrap, issue, refresh or accept arbitrary client-supplied bindings.
- Bind the independently authenticated session's opaque pin and monotonic
  revision to the exact tenant, router, Ship, pilot, Auth principal and an
  expiry. Hold the actual access credential in platform-side private custody,
  never in application input, diagnostics or persistent plain text. A missing
  or changed binding denies; no session binding from previous boots is trusted
  without independent recovery.
- Use a canonical login and PKCE resource-bound access token with `openid`
  scope, one exact configured HTTPS resource audience, and no delegated actor.
  It is not an ID token or refresh token. No DPoP or certificate proof is
  fabricated; if canonical Auth requires one, this bearer-only path denies.
- The trusted Auth policy owner must separately authorize the exact human
  principal with selector `id:<principal-id>`, action
  `terminal.session.resolve`, and resource `Principal::caller()` for the
  exact tenant/router/Ship/pilot. A naked ID or an unrelated Ship cannot match.
  This is membership/session admission, not tool access or operation authority.

Every resolution performs fresh canonical self-introspection and authorization
under the shared Authority mutex, clears the per-call resource/presentation
context, and rechecks the current binding afterwards. The hosting integration
must use the same mutex for all Authority calls and supply their actual
per-request resource/presentation inside it. No cached authorization is used.
The existing signed application admission, catalogue/publisher check,
canonical Guard, replay fence, destination authorization, and Zero Workload
receipt are separate and still required for actual effects.

## Qualification boundary

The named-member PKCE and denial test uses the exact real Auth core and
a disposable in-memory FileRack, not an installed Auth service or an
application login migration. Production Auth storage, identity custody,
OIDC browser integration, installation and serving recovery are open.
