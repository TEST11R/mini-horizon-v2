# Build 5C: bounded isolated-provider health framing

Parent: `dd8986dee6ea23285c1192906fb30abfd0ccc25e`.

Introduces versioned health-only message framing for the future private
provider channel. A fixed 20-byte header is parsed before body allocation;
unknown versions, IDs of zero, trailing/truncated bodies, and lengths above
1 KiB are rejected. No invocation command exists. The future authenticated
transport may correlate one reply against an exact request and absolute
deadline. Wrong IDs, malformed frames and stale/duplicate replies do not
extend the deadline or create readiness. Framing and reply tracking alone
do not authenticate any provider or start any process.

Local Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy with warnings as
errors, locked offline tests (24 passed, none failed or ignored) and locked
offline release build all passed. Test fixtures cover bounded parsing and
reply correlation/expiry with a deterministic clock.

Next: stage-to-health lifecycle with fresh trust and authenticated process
custody, then qualify real confinement on a suitable lab host. No process
host, external provider execution, production Auth, or deployment is
qualified. Do not replace denied namespace isolation with a weaker launch.

Published: `ddda7ec679ccbca2e4a1d0bb599b5e70c460505d`.
