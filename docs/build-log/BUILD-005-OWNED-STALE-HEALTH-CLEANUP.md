# Build 5: owned stale health cleanup

Base `7f425947064bfafee446728a221e8811ed4fef9b`.

Withdrawing an obsolete health channel now closes the old socket only for its owning supervisor; it does not unregister the replacement candidate. A sibling supervisor or wrong quarantine cannot probe or close the current channel. This is health-only local bookkeeping, not evidence of provider process startup, shutdown, or isolation.

On srv22075 Rust 1.85.0, locked/offline `sh ci/check.sh` with Git disabled exited 0: formatting, strict Clippy, 76 tests in 12 suites, and locked release. The separate exact socket-custody regression also passed under unprivileged UID/GID 65534, with empty environment except system PATH, no supplementary groups and no new privileges. It verified obsolete peer EOF, that the replacement stayed open after foreign calls, and normal owner withdrawal.

Exact Git blobs:
- `src/provider_package/supervised_health.rs`: `2578e14e85a16130896870952ec4c6041069a865`
- `tests/provider_package.rs`: `4f6cdb35c3be532c1faa3724629386d8f2c90c49`

Development stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-stale-health-ownership`. Evidence `.build-tools/ci-dot-stale-health-ownership/{output,exit}` and `.build-tools/ci-dot-stale-health-unprivileged/{output,exit}`; selected case `health_custody_requires_current_stage_generation_and_trust`. The UID 0 full suite alone does not exercise Linux peer credential assertions that require nonzero UID/GID. The separately observed nonroot execution does. No service was changed and no provider process launched.

Separately, pinned Terminal read compatibility on `7f425947064bfafee446728a221e8811ed4fef9b` passed both modes on srv22075 with Rust 1.89.0, locked/offline/Git disabled: 21 exact sources copied, two selected signed-read tests in each mode, exit 0. This does not qualify live Terminal enrollment. Log: `.build-tools/ci-dot-inline-expiry-terminal/{output,exit}`.
