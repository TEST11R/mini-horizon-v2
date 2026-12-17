# Build 8: Terminal connector enrollment decision before signed capture

The exact pinned product domain `92ffdabcaead4c0172edfb9be6ee4271f1671717`
is used to compute the candidate connector generation from a scoped ticket,
signed claim, and read-only ceiling. It rejects an incorrect proof key.
The candidate's public key, connector, and generation feed the same
real Terminal signed-reply and current Ship membership checks used in the
two portable V2 tests. A replacement claim returns retirement of the prior
generation, and its new key and generation cannot verify the old reply.
Both exact and preview behavior remain distinct.

These are test records and in-memory domain decisions. The tests perform no
production enrollment, ticket-spend transaction, connection, or filesystem
read. Tests ran on srv22075 via
`sh ci/check-terminal-read-evidence.sh PATH_TO_PINNED_TERMINAL` with locked
offline Rust 1.89.0 and Git disabled. Evidence:
`.build-tools/ci-dot-terminal-enrolled-producer/{output,exit}`.
