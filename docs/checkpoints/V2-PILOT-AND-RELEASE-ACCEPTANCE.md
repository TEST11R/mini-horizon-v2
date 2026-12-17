# Mini Horizon V2 and Terminal V4: pilot and release acceptance

**Status:** The core and pinned lab cases are working. A live Terminal pilot and production rollout are not verified. This checklist records acceptance criteria; it does not authorize service changes, access to secrets, or deployment.

## First live pilot: all three gates must pass

1. **Verify real app and resource authority.** Match the stable V2 application ID to the installed OAuth registration, verified publisher, signed Terminal release, exact V2 manifest fingerprint/version, tenant and current deployment revision. Separately verify the current Ship/device and exact FileRead grant through the installed authority. A matching lab identity, browser sign-in or device receipt does not substitute for app enrollment and operation authorization. Keep credentials outside the handoff.
2. **Qualify the actual test environment.** Show the provider can start with required isolation intact on the designated pilot setup and prove the approved SSDB service can recover in a disposable environment with correct authority after restore. Verify the restored data and deny stale or revoked requests. Compilation, a file-only database fixture, a health socket or an unchanged failed host probe is not this gate. Do not bypass a host control.
3. **Observe one authorized read end to end.** Read a harmless provisioned file using the exact Ship/device scope over the approved cross-host route; validate the expected bytes under the signed result. Obtain independent, operation-specific closure under the same scope and attempt. A successful reply or a healthy persistent worker alone does not establish closure. If the outcome is uncertain, reconcile it rather than dispatching another read.

When recording evidence, include exact source and artifact revisions, intended hosts and scope reference, verified outcome, denial/restore observations and the point at which the operation was independently closed. Store credentials separately. A stable V2 application ID must not turn into a new catalogue record on each rollout. In a later disposable replacement test, advance the same identity's deployment revision, reject old handles, and confirm a separate authorized fixture app can continue using the shared runtime.

## Production readiness: additional acceptance after the pilot

- **Terminal V4:** Verify Console, reconnect and access revocation end to end. Record each agreed integration surface (including enrollment/inventory, MCP or supported ZERO where in release scope) as tested or explicitly deferred.
- **Both products:** Verify independently installable, signed, version-pinned release bundles; prove backup and restore from off-host copies in an isolated instance, including reconnection, current authority, and recovery of a known test result. A binary rollback is not a database restore.
- **Rollout:** Prove the exact installed versions and healthy service on designated hosts under the approved cutover and recovery plan. Recheck expected access and an explicit denial. A local build, a fixture pass, or a prepared package is not a completed rollout.

Mini Horizon's native host remains the default. Optional remote workforce capacity and any later second-product onboarding are not evidence required to get the first Terminal pilot started. A second fixture client exercises isolation; it does not itself constitute a second deployed product.

## Verified starting point

- At `38e993e281af80b266317b5648defa0e41b60da5`, 86 core tests and a locked offline release passed on the development VPS. The qualification-fence test verifies an in-process stale completion is rejected; it is not proof of external closure.
- At `6cce273163fa72f18418513c9c6e1e551f96cbd4`, both pinned Terminal signed-read modes passed, with 21 exact upstream source files verified. These are local and disposable evidence, not enrollment in the installed authority.
- See [the builder handoff](V2-NEXT-BUILDER-HANDOFF.md) for source hashes, storage fixture results and exact evidence boundaries.
