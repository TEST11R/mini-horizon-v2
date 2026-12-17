# Build 8: pinned connector helpers observe and read a real disposable file

Use `sh ci/check-terminal-read-evidence.sh PATH_TO_PINNED_TERMINAL --connector-file-observation`.
The pinned source export must include the connector typed read source
`f7ff2808661823dd6c007168350be0389fac1d26` from Terminal
`92ffdabcaead4c0172edfb9be6ee4271f1671717`. The runner verifies that exact
blob before compiling only the existing private-root, pinned path, FileStat,
identity, and bounded-read functions. It creates a private temporary file
under its own test directory, observes it and reads four bytes at offset
4096, checks that a subsequent file change invalidates the prior identity,
and feeds the captured metadata and bytes into the signed Terminal/V2 test.

This does not execute the full connector or measure a live service. The
signed dispatches, enrollment and authority records are still lab inputs.
The default command, without the option, verifies the in-memory metadata
case. Both runs use locked offline Rust 1.89.0 on srv22075, Git disabled.
Evidence: `.build-tools/ci-dot-terminal-real-file-observation/{output,exit}`
and `.build-tools/ci-dot-terminal-default-file-observation/{output,exit}`.
