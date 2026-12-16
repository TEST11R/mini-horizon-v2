# Build 4 follow-up: native application cutover and scoped drain

Parent: `0571154eb52a2617c7d340a750d7970f01609c99`.

The trusted local embedding can retire or replace an authenticated app
deployment by expected revision. On a successful catalogue transition it
cancels queued and running work for that exact tenant, app and old revision,
and reports reclaimed or pending native cleanup. No other app or shared
provider is stopped. Old attempts can no longer complete and old receipts
cannot be read through the replacement. The replacement can reuse a request
ID without replaying results from a prior deployment. Within one revision,
repeated submissions still refer to the same task. The SDK exposes authorized
revisioned snapshots of queued and completed state.

Rust 1.85.0 `sh -x ci/check.sh`: formatting, Clippy, 43 tests (zero failed or
ignored) and locked offline release passed. Regressions include wrong-app
and stale-revision retirement, cleanup after grant withdrawal, another app
taking the reclaimed slot, and stale handles and receipts after direct
replacement. This is the in-process native path; no provider, service,
remote worker, or Terminal V4 was launched.
