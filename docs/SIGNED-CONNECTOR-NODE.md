# Canonical AMF node: strict signed connector mode

AI work, NOT RELEASE, not independently reviewed by a human specialist.

The existing canonical node now has an explicit signed-connector
composition. The trusted platform embedding provides current scoped
manifest custody and current publisher trust, independently of application
input or session identity. There is no second router, authority, or
transport. Existing legacy trusted fixture composition is unchanged.

In signed mode, discovery verifies each exact current stored catalogue
entry and its matching signed metadata. Dispatch validates the current
manifest, consumes the existing canonical Guard nonce only after the
separate destination effect check, refreshes canonical catalogue and
identity, then re-resolves the same signed manifest and signer trust.
The ordinary destination revalidation follows before one execution.
A missing, substituted, expired or withdrawn manifest never falls back
to legacy mode. Result bounds are enforced on the returned bytes.

ERA ARM64, Rust 1.89.0, offline:
- Focused real canonical port memory-store scenario test passed (success,
  repeat denial, publisher signature tampering, withdrawal after Guard
  consumption before effect, missing grant): job_ca88ee05c822.
- Canonical runtime full 11 tests passed (one native test ignored in the
  default run); strict Clippy, formatting and optimized build passed:
  job_deccd3090f0f.
- The tracked disposable native SSDB restart runner, verified CLI
  ce5cd4d24075b15bf8ed31f5d31f8fbb276b654d89f3cbecfeb65867f7ab5174,
  passed both explicit seed and reopened phases, job_0eb5efebf5a8.
  In addition to the original exact storage, catalogue, grant revocation
  and replay checks, it now demonstrates exact signed connector metadata
  and a real canonical node invocation to a synthetic effect destination
  using a separately enrolled test DB. The same signed call with an
  unexpired consumed Guard nonce is refused after an actual engine restart.
  No production key, policy, model, or live customer data is used.

This is a real native SSDB and canonical Guard test, but connector
publisher custody and the effect destination are synthetic fixtures.
Production does not yet select signed mode. The platform-owned native
MCP/Zero Workload integration, externally provisioned signed manifests and
publisher custody, Terminal Gateway's app-client wiring, remote ANP
application traffic and real browser/live release qualification remain
open. The prior optional Terminal-host CPU integration is lab-only; its
HTTPS route is not proof of a separate production fabric and must not be
expanded as a Terminal-owned transport.

Root regression on the same source: all 121 root Rust tests, strict
all-target Clippy and formatting passed (job_7ec4a11b9c4b).
