# Build 8: dedicated Terminal child observed independently

The runner verifies exact Terminal `92ffdab` native delivery source blob
`a2cc60acbc167c0f4165622c4ca754bbc5376642`, then compiles the existing
one-shot observer, its trait and clock. The fixture uses the pinned
Terminal domain and exact V2 recovery; it supplies only the error
variants used by the extracted helper.

A disposable dedicated child reads an inert file and returns a real
device-signed lab reply. The parent verifies that reply separately.
While the child waits for its private gate, the helper does not observe
closure and V2 still requires independent evidence. Re-observing the
same timed-out helper does not upgrade the verdict. A different exact
fixture operation succeeds on a separate child, and a mismatched request
cannot establish closure. Given the known lab commitment, V2 can then
consider terminal metadata. No real SSDB commit, production worker,
secret credential, socket or operation on a deployed host is used.

`sh ci/check-terminal-one-shot-closure.sh PATH_TO_EXACT_TERMINAL`
ran on srv22075 with Rust 1.89.0 locked offline and Git disabled.
Evidence: `.build-tools/ci-dot-terminal-oneshot-closure/{output,exit}`.
