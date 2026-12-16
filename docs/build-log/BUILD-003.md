# Build 3: provider lifecycle and scoped binding handles

Parent: `0358243b5ac1d01f664a59bb85ee2aefc7ac51ab`.

An in-process controller keeps provider activation separate from catalogue
metadata. Healthy, qualified evidence alone cannot enable app invocation.
Bindings are scoped to the authenticated app, tenant, requested capability and
operation, exact provider generation, client revision, grant revision and
runtime instance. Missing authority denies. Drain/disable fence prior handles;
a disabled replacement must receive fresh health and qualification evidence.

Rust 1.85.0, `sh -x ci/check.sh`: formatting, Clippy with warnings denied,
locked offline tests (12 passed, 0 failed/ignored) and locked offline release
build all passed. Tests cover two clients sharing one provider without being
able to use each other's handles, missing/revoked authority, unrequested
operations, cross-runtime handles, and stale provider generations across
replacement. No provider process, task executor, durable store, or canonical
Auth/AMF adapter exists yet. Next: native host resource reservations and an
in-memory task engine for a bounded built-in operation.

Published: `dd5158761b0b6a69843b5a9b131983e4f26a15f1`.
