# Build 8: a real private journal witness blocks a same-epoch retry

The optional portable Terminal lab uses the exact pinned Terminal nonce
helper in a disposable fail-stop child. The parent reads the actual
32-byte durable digest and compares it with the independently verified
signed dispatch before supplying a scoped task witness to V2. In the
same storage epoch, the witnessed queued task must reconcile its unknown
outcome and cannot receive a new attempt fence. An unrelated queued task
remains eligible for its normal revision fence. With no supplied witness
the original planner retains its existing baseline decision.

Task/epoch scope is a fixture mapping; no live storage, owner receiver,
credential, production service, or new execution was involved.

Both portable modes run on srv22075 with Rust 1.89.0 locked offline and
Git disabled. Evidence:
`.build-tools/ci-dot-terminal-current-epoch-witness/{output,exit}`.
