# Build 8: reusable full pinned Terminal composition check

`ci/check-terminal-v4-client.sh` now accepts optional `--all-tests`
to run all included core runtime tests and pinned Terminal tests
together. The default still selects the original five Terminal
contract tests. Source-export verification and locked offline
compilation are unchanged.

On srv22075, `sh -n ci/check-terminal-v4-client.sh` passed. Missing
path, duplicate flag and unknown flag each returned exit 2 before
compilation. With Rust 1.89.0 and Git stubbed,
`sh ci/check-terminal-v4-client.sh "$tools/ci-dot-008b/pinned-terminal" --source-export --all-tests`
exited 0: 18 passed, zero failed, none filtered. Terminal source
pin `a7563bd182940c294979f164f079b25e31c9add6`; V2 runtime and
fixture are the exact tested components of `c314f2fa44e4773ea152bcec45897735cf8f9b21`.

Exact runner blob `3c4d99ff2fe1b738d8b1310df84a4ae5afc86030`, SHA-256
`a7b187ef4a635e3e00a5bdef8cdfaac957a04649afb4f7155da7e5833042ea9d`.
No GitHub Actions dependency, live File Manager, provider activation
or authenticated product enrollment was exercised.
