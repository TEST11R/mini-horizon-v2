# Build 8: compose the pinned Terminal contract with captured-window preview

The pinned Terminal v1 Workloads lab can now supply an already
captured bounded window from its trusted fixture. The app's claim
does not supply the bytes. The adapter confirms the exact member
grant, device, request key and byte range before using the native
captured-preview path. A changed offset is refused. The fixture
returns the expected bytes at source offset 4,096, without
constructing a complete file or claiming source EOF. Existing
member, cancellation, and retired-readback checks remain.

`sh ci/check-terminal-v4-client.sh "$tools/ci-dot-008b/pinned-terminal" --source-export --all-tests`
on srv22075, Rust 1.89.0, locked offline, Git stubbed, exact Terminal
source pin `a7563bd182940c294979f164f079b25e31c9add6`: exit 0,
18 passed, none filtered. Fixture `ci/fixtures/terminal_v4_client.rs` blob `12d25cc554a59416f5c4ae1cd343a5694ad68ba9`,
SHA-256 `802eec3ef1f1405a34572c06ec90e9154420ff13ec1d602c43067be5ff0c7c07`.
Formatting passed. Core `47e1bb28be7bdfbad5c79e0dc46068d91b7232fb` passed 69 VPS tests,
formatting, strict Clippy and locked release.

The Terminal source baseline `92ffdabcaead4c0172edfb9be6ee4271f1671717`
authenticates the exact device-scoped dispatch and signs output
metadata and bytes. It does not return the entire file. The
older Bridge startup VPS tree matched the published read worker
and typed request source blobs inspected for this contract, but
its workspace manifest/lock do not match that baseline. It was
not built or run as current Terminal.

This is a composition check with synthesized bytes and authorized
fixture identities, not real file capture, Arcum Auth enrollment,
live Ship access, provider activation or deployment.
