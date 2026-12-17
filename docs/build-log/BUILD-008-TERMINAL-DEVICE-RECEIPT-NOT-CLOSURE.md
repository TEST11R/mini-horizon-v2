# Build 8: the typed Terminal device receipt does not close an operation

The portable signed read test encodes and decodes the actual product-domain
`Queued` and `Completed` messages from Terminal
`92ffdabcaead4c0172edfb9be6ee4271f1671717`. The queued acknowledgement
correlates with the exact signed dispatch, not another request using its
nonce. The completed message carries the already verified device receipt.
Neither device message is passed off as a durable commit or independent
closure.

The V2 planner denies a terminal write on missing evidence, rejects
closure for a different dispatch, and accepts matching commit and closure
only as a versioned metadata proposal. The separately authenticated
receipt and closure structs are represented by synthetic planner inputs
in the test. No terminal write or independent owner process is executed.

Both default and real-disposable-file runner modes use Rust 1.89.0 offline
and locked on srv22075, Git disabled. Logs:
`.build-tools/ci-dot-terminal-receipt-not-closure/{output,exit}`.
