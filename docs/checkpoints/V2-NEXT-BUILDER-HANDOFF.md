# Mini Horizon V2: continuation prompt for the next builder

Read [the active build directive](V2-CONTINUOUS-BUILD-BUILDER-PROMPT.md)
first. Then fetch and verify the current `implementation/continuous-build`
head. Respect concurrent commits; use this handoff to find the next work,
not to overwrite changes or invent new permissions.

## Verified facts for this batch

- `7f829ce4533473c72671a07b6d845f2edcd0b966`: queued recovery confirmation now requires both
  the exact committed fence request and a fresh row. The file-backed SSDB
  tests reject historical receipts after overwrite or restore.
- [Build 6L evidence](../build-log/BUILD-006L.md): `sh -x ci/check.sh`
  passed 49 V2 tests, lint, and locked release. The pinned SSDB storage
  suite passed 22 tests (four crash cases), and the pinned client suite
  passed 15. No service was started.
- [Build repeatability](../build-log/BUILD-000A.md) was verified on the
  prior source checkpoint. The native app preparation and provider health
  deadline changes remain in the branch.

- [Workspace cutover check](../build-log/BUILD-000B.md) now verifies
  the actual source bytes against the exact published Git tree. Four
  disposable Git fixture tests passed locally; no server copy was attempted.

## Continue from here

1. If the registered Fleet connection is exposed, select **srv22075** and
   verify the host and large data volume before creating `horiozn-v2`.
   Migrate the latest verified source through Fleet. Verify it with
   `ci/verify-source-checkout.py` from a trusted copy of the tool, then
   run the locked build with a separate target directory. Keep the cloud
   copy intact until the new workspace passes. The gateway is only a routing hop. Do not build or
   copy files on it; do not use the deployment server for development.
2. On that authorized, disposable development workspace, run the locked
   local checks. Advance provider isolation only with the unchanged
   `ci/check-provider-isolation.sh` and the separate child-peer probe.
   Qualify the actual enrolled SSDB service separately with
   `ci/check-ssdb-service.sh`, using the pinned source in its fixture
   manifest and no production data. Do not substitute easier probes.
3. While the host or live gate is unavailable, advance independent safe
   work locally: provider package/lifecycle checks or source-pin and
   receipt checks for SSDB. Never relax isolation, fabricate authority,
   start remote execution, or call a fixture a Terminal V4 pilot.
   Terminal V4 is an application client; the native host remains the
   default target and is not registered as a worker.

Make a coherent implementation batch, run `sh ci/check.sh` locally, verify
the published commit on the implementation branch, and update this handoff
with what passed, what remains, and the next concrete action. GitHub Actions
is supplementary. The ten-minute wake is fallback, not the pace of the work.
