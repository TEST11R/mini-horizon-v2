# Build 5Q — carry installation identity across the audit handoff

Baseline: `f6fb22c7e55ba882600c93f5e678a1a38f8c8`.

The trusted launch authority now returns an installation ID along with
its approval revision for the exact stage. The audit adapter receives
both fields before acknowledging the intent. The pre-spawn boundary
rechecks the complete approval, and the backend receives the matching
installation, revision and audit intent identity.

The combined Bubblewrap lab changes only the installation ID during
the audit step while keeping the revision stable. The backend is
withheld. The approved fixture receives the same installation ID the
audit adapter observed and completes the supervised health probe.
The lab uses test-only identity and authority. A production adapter
must resolve the persistent installation record and bind it to the
current exact stage before returning approval.

Local evidence with Rust 1.85.0 and Bubblewrap 0.12.0: `sh ci/check.sh`
passed formatting, Clippy, all 51 tests and locked release. Both
standalone preflights, the combined supervised probe and byte-identical
release builds passed.
