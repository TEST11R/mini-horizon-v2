# Build 4 follow-up: prepare the whole local application manifest

Parent: `ebb79b3c21bcfa5822bd026f9ae5278dce6e1345`.

The local client can prepare exactly its verified manifest's operations as
a set. Required operations are checked first. A failed required operation
or stale grant during final revalidation returns no prepared handles.
Missing optional operations are explicit gaps, not a grant to try another
operation. Preparation does not start a provider or declare readiness; use
still rechecks each exact binding and native capacity.

Rust 1.85.0 `sh -x ci/check.sh`: format, Clippy, 47 tests (zero failures or
ignored) and locked offline release passed. Tests complete a task with a
prepared handle, reject cross-app use, omit an unavailable option, reject
a partial required set, and withhold all handles after a grant rotates
during preparation. A structurally blocked manifest makes no grant checks.
No deployed app, external provider, or Terminal V4 pilot.
