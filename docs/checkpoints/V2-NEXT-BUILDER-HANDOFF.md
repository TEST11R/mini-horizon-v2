# Mini Horizon V2: continuation prompt for the next builder

Read [the active build directive](V2-CONTINUOUS-BUILD-BUILDER-PROMPT.md)
first. Then fetch and verify the current `implementation/continuous-build`
head. Respect concurrent commits; use this handoff to find the next work,
not to overwrite changes or invent new permissions.

## Verified facts for this batch

- `f9a1e315679369b34db2a3984479f3b140ff1b4a`: prepare all required
  app bindings or return none, identify missing optional ones, and recheck
  every grant before returning the set. The native host completed the fixture.
- `6e7ef35caba1440de3ab7fe3a5fdda4111d4ea41`: one absolute deadline
  covers each supervised health exchange, including publisher checks before
  and after the socket reply. A late check does not yield readiness.
- [Build evidence](../build-log/BUILD-000A.md): 48 V2 tests, lint and offline
  release passed at the source head above; two fresh builds produced
  byte-identical native library and peer fixture. The latest pinned native
  SSDB suite passed 22 tests at `ebb79b3`, not an enrolled service test.

## Continue from here

1. If the registered Fleet connection is exposed, select **srv22075** and
   verify the host and its designated large data volume before creating
   `horiozn-v2` there. The gateway is only a routing hop. Do not build or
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
