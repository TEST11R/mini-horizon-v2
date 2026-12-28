# Actual independent Arcum Auth HTTPS composition — 2026-12-28

AI work, NOT RELEASE, not independently reviewed by a human specialist.

Mini Horizon source parent: 860730bcbc04c9da29f9540f6034c2b61342864e.
Independent Arcum Auth source: 0d425816ea4fe4eeb42d7f67c44417faf472eb4c.
Independently built Auth executable SHA-256:
ddffdfaac49504ba8a27614df8a2bcbb0881a8011e8b0bc19831dece9846606b.
Pinned native SSDB executable SHA-256:
ce5cd4d24075b15bf8ed31f5d31f8fbb276b654d89f3cbecfeb65867f7ab5174.

## Actual defect and fix

Real independent Auth login completed with current signed OIDC ID, PKCE,
membership, separate effect grant, revocation and logout. However immediate
second login was denied because the conservative rounded elapsed-time
admission value was written into the observed caller wall-time floor.
Failure-first jobs e617a3738481 and 4de77bbfd76a confirmed the second browser
was refused.

The wall-time floor remains monotonic on begin/finish; expiry and concurrent
completion checks continue to use the conservative elapsed-time bound.
No grant, token, issuer, proof, membership, scope, expiry, destination or
AMF Guard check is removed. Deterministic synthetic same-wall second begin
and genuinely earlier wall time are tested. The actual process fixture
also verifies a second login and rollback refusal.

## Repeatable local qualification on ERA

Rust 1.89.0, offline locked canonical-runtime:

- cargo test --offline --locked --release --features external-auth
  (21 passed, two opt-in tests ignored)
- cargo clippy --offline --locked --release --features external-auth --all-targets -- -D warnings
- cargo build --offline --locked --release --features external-auth
- With independently built exact Auth binary set in MH_ACTUAL_AUTH_BIN:
  cargo test --offline --locked --release --features external-auth --test actual_auth_https -- --ignored --nocapture
- For native storage additionally set MH_ACTUAL_AUTH_RACK_ROOT and
  MH_ACTUAL_AUTH_CONNECTION to a new disposable native rack with the
  exact fixture marker and independent explicit 256-wake enrollment.
  No existing deployed quota or data is changed.

Final job 9bddf257393f exited 0: full suite, strict Clippy, optimized build,
actual independent file-rack composition (1.47s) and independent native
SSDB composition (26.04s). All actual named login, signed issuer,
wrong browser/state/replay, membership-only denial of write, separately
scoped write authorization, read-vs-write denial, rule deletion, real
logout, later membership revocation and genuine wall rollback checks pass.
An earlier native harness used now()-10 after more than ten seconds
elapsed; corrected to a provably earlier actual input in the final fixture.
No retry on the previous rack.

This qualifies the actual V2 client with the separate Auth process under
the described lab modes. It is not a browser or live deployment, production
trust, AMF execution permit, Zero OS protection, or ANP production readiness.
