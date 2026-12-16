# Build 4: two app clients reclaim an expired native slot

The integration test uses one built-in native slot and two separate
authorized app clients. The second app's authority callback waits
until the old slot's own deadline, then the queue reclaims it and
starts the second app. Late completion with the first attempt is
stale; the first task retains its Expired observation and no result.
The second completes the one expected arithmetic operation.

On srv22075 Rust 1.85.0 `sh ci/check.sh` exited zero: formatting,
strict Clippy, 66 tests across 12 suites and a locked offline release.
The behavior tested is the local arithmetic queue only. No process
or network provider, remote worker, user credential or product
Terminal app was invoked.
