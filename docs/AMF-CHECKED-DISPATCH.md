# Checked AMF dispatch on a fresh canonical snapshot

AI work, NOT RELEASE, not independently reviewed by a human specialist.

The platform consumer previously performed a full native observation just
before the canonical node's own dispatch refresh. The new checked entry
point accepts the previously observed digest and revision, plus exact
operation bytes/nonce/deadline, and performs caller-specific typed preflight
on the node's own freshly loaded canonical observation. Tenant/router and
generation are supplied by the independently verified node, not the app.

Both old and new dispatch entry points use the same internal dispatch
implementation. Signed mode still verifies all current signed discovery
records; the exact target is verified again for Guard authorization and
then current custody, signer and independent destination authority are
rechecked after the final fresh catalogue and identity read. A stale
pin or identity, rejected typed preflight, failed final fence or expiry
never dispatches an effect. A consumed nonce is not retried. The client
must still perform the existing post-effect current result check for AI.
The callback is trusted bounded composition, not caller-supplied code,
a grant, or an alternate execution route.

ERA ARM64, Rust 1.89.0, locked offline:
- 13 canonical tests and one opt-in native test ignored in ordinary run,
  strict Clippy and optimized build passed job_07f413049f20.
- Native actual SSDB restart runner (same pinned CLI) seed and reopened
  phases passed on checked signed dispatch (5.55s and 3.47s),
  job_9fb637a467af. Replayed unexpired consumed grant refused after restart.
- Final 14 ordinary tests, one opt-in ignored, strict all-target Clippy
  passed job_7c0e54d58130. The new counted canonical-store test confirms the
  old redundant observe+dispatch did three service scans, checked dispatch
  does two, both perform two independent effect checks and exactly one
  execution. Stale pin, rejected preflight and session withdrawal before
  admission do not consume the nonce; a fresh positive control succeeds.
- No production policy, fixture budget at runtime, live state or remote
  transport changed. Native fixture uses synthetic publisher and destination.

This checkpoint is not the completed platform three-family acceptance.
Next repin Zero's existing platform adapter to the checked node,
retain typed result/identity checks and test the actual native IPC path.
