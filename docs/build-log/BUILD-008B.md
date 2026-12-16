# Build 8B — run the pinned Terminal client fixture without Git

Baseline: VPS runtime source `0ec62352e4f244f26cde7c5c254a0643433d310e`.
Terminal V4 fixture source: `a7563bd182940c294979f164f079b25e31c9add6`.

The existing Terminal client lab can run against a source export without
a network fetch or a Git executable. The export declares its pin and the
harness verifies the pinned blob hash of each of the three files it
actually uses. Normal checkout mode still verifies HEAD. Export mode
does not attest to full repository history.

On srv22075, Rust 1.89.0 ran
`sh ci/check-terminal-v4-client.sh PATH_TO_PINNED_EXPORT --source-export`
offline. Git was replaced on PATH by a fixture that fails if called.
Tampering with the pinned manifest was rejected before compilation; the
exact export compiled and the read-only capability discovery and
operation-denial regression passed. Target and scratch files stayed on
the development data volume. No live Terminal enrollment, Ship authority,
or production V2 provider was activated.
