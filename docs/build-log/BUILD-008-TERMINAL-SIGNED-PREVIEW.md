# Build 8: signed short and empty Terminal previews

Read fixture for Terminal product-domain pin
`92ffdabcaead4c0172edfb9be6ee4271f1671717`.
The separate V2 preview grant is required for unpinned results and the
exact read keeps the exact-read grant. The actual signed replies contain
two bytes or zero bytes from a four-byte request at offset 4096. V2
receipts retain the requested and delivered lengths, do not assert EOF,
and do not convert previews to pinned results. The exact-read test remains.
Both use real signed verification with disposable test keys and a lab-only
authorization and file observation. No file, network, or service is opened by
the test.

Test command: `sh ci/check-terminal-read-evidence.sh PATH_TO_PINNED_TERMINAL`,
srv22075, Rust 1.89.0 locked offline with Git disabled. Evidence and exit
status are in `.build-tools/ci-dot-terminal-signed-preview/{output,exit}`.
