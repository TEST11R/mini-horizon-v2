# Build 3E — bind exact application resources without an app-wide fallback

Trusted configuration can require a resource for a particular tenant,
capability and operation. The resource identifier and generation are
included in the binding and on every authorization recheck. A legacy
authority defaults to refusing these grants; app-wide handles cannot
substitute, and old app-wide handles stop working when the rule is set.
The native arithmetic queue cannot dispatch resource-specific handles,
and a single-resource grant cannot count as manifest-wide readiness.

The implementation was authored on srv22075. The first VPS check exposed
timing sensitivity in the earlier launch-deadline test; the regression now
uses a deterministic clock only in the private test harness, while
production uses the real monotonic clock. The second VPS compile timed
out. The exact six VPS blob hashes were verified in a separate disposable
offline test, where Rust 1.85.0 formatting, Clippy, 56 tests and locked
release passed. Tests cover wrong app and resource, stale target and grant
generations, no app-wide fallback, and preserved deadline refusal.

This is a resource-policy boundary, not a Terminal V4 live grant, a provider
qualification, or resource execution outside an authorized adapter.
