# Build 3 follow-up: compare the exact app manifest with current bindings

Parent: `b8eea5820366d597e71e42d882cab4992326126a`.

The binding coverage API reports missing required and optional app
operations alongside the metadata plan. Every supplied handle must match the
verified scoped client and current provider, client and grant revisions. The
diagnostic refuses duplicates, revoked or stale handles and operations not in
the current manifest. It never mints a binding, declares production readiness
or starts a provider. It provides the app bootstrapper a bounded check rather
than conflating discovery with readiness.

Rust 1.85.0, `sh -x ci/check.sh`: format, Clippy with warnings denied,
39 tests (zero failed/ignored), release all passed. The regression shows a
required gap, verifies valid binding coverage, keeps the optional gap separate,
and rejects duplicate/revoked handles. No real server, authority, or Terminal
pilot was exercised.

Published: `32f5d996214f5028168c43fe605cc40542d413bb`.
