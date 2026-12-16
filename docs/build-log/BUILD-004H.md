# Build 4 follow-up: reserve and finish tasks through the native host driver

Parent: `20fd8eb5997f17611d3dc7b46c3f5d6d5ca5fe63`.

The embedded app interface can submit, observe progress or cancel its scoped
task, but cannot drive execution. Only the trusted runtime handle exposes
native start/finish. The driver still revalidates the app and exact binding
and cannot inject output into the opaque attempt token. This is an API
boundary inside one process, not an OS security sandbox.

Rust 1.85.0 `sh -x ci/check.sh`: format, Clippy, 40 tests and release passed.
The assembly fixture demonstrates two app identities, refusal of a different
identity driving the first app's ticket, observable running progress, and an
exact host attempt finishing the first app's native operation. No provider
process or network worker was started.

Published: `bdc2f1ff73ca09ac1215842d52ce3c09607860d6`.
