# Build 3F — prepare a whole resource grant set or return no handles

An application can prepare a bounded, explicitly listed set of operations
for one resource generation. Duplicate requests fail before authority
checks. A denied member or changed grant revision returns no set, even
when another member passed. Successful preparation still requires exact
resource revalidation at use; it does not grant app-wide readiness or
execute any operation.

The offline Rust 1.85.0 suite passed formatting, Clippy, 57 tests and
release. The pinned Terminal read-only and resource-scope fixture tests
both passed under Rust 1.89.0 without Git, using the new preparation API.
This verification used the disposable fallback after the VPS compile
delays; the source is being staged separately on its development volume.
No production Terminal enrollment, Ship grant, or isolated provider was
activated.
