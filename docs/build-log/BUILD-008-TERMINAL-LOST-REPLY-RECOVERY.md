# Build 8: nonce claim survives a lost reply without proving completion

The pinned Terminal connector nonce helper from source
`f7ff2808661823dd6c007168350be0389fac1d26` runs in a separately
launched disposable test process using an inert signed read dispatch.
The process exits with the expected fail-stop status after the actual
helper syncs the nonce claim but before returning an outcome. The parent
reopens the directory, sees the exact original dispatch digest and
cannot claim again.

The V2 planner receives no committed receipt and no independent closure.
It holds the attempt unresolved, cannot propose a terminal write, and
classifies a simulated older-epoch queued row as an unknown outcome rather
than fresh work. The row and epoch are fixture inputs, not live SSDB or
a claim about a real host reboot.

The optional real-file and default in-memory modes were run on srv22075
with Rust 1.89.0 locked offline, Git disabled.
Evidence: `.build-tools/ci-dot-terminal-nonce-lost-reply/{output,exit}`.
