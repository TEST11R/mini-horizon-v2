# Build 4 follow-up: ordinary native-only runtime composition

Parent: `32f5d996214f5028168c43fe605cc40542d413bb`.

LocalRuntime assembles native capacity, catalogue, verified app bootstrap,
bindings and task queue. The trusted embedding must supply both verifier and
operation-authority interfaces; there is no permissive default. A client
uses only its verified manifest and evidence to plan, bind, submit, observe,
cancel or drive the existing bounded built-in operation. A trusted
configuration surface remains separate from the client interface. This is
in-process startup with no live Auth/AMF, listeners or remote worker.

Rust 1.85.0 `sh -x ci/check.sh` passed formatting, Clippy with warnings
denied, 40 tests (zero failed/ignored), and release. The integration regression
registers two identities in one runtime, rejects using one app credential
for the other, confirms binding coverage, refuses foreign observation and
cancellation, and obtains the original app's native result without a worker
catalogue registration or fleet lease. Fixtures supply lab authority only.
Not a deployed service or the Terminal pilot.

Published: `20fd8eb5997f17611d3dc7b46c3f5d6d5ca5fe63`.
