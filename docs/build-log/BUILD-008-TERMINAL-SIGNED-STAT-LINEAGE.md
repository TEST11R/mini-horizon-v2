# Build 8: exact Terminal read derives its pin from an earlier signed stat

The exact product domain pin `92ffdabcaead4c0172edfb9be6ee4271f1671717`
is used to independently sign and check FileStat and FileRead dispatches.
The signed earlier stat has the same typed path and current authority as
the read, apart from job and operation digest, and must cover the exact
offset and length with the expected nonzero 32-byte identity. The lab
rejects a different identity, an insufficient range, the wrong path, a
different generation, a late observation, and altered bytes. Preview
cases stay unpinned.

FileStat payloads are synthetic values serialized in the exact connector
JSON shape; no real file observation, production credential, network, or
service is involved. The Rust 1.89.0 portable runner uses locked offline
builds, Git disabled, on srv22075. Test command:
`sh ci/check-terminal-read-evidence.sh PATH_TO_PINNED_TERMINAL`.
Evidence: `.build-tools/ci-dot-terminal-stat-lineage-v2/{output,exit}`.
