# Build 8A — compose pinned Terminal V4 capability discovery with V2

Baseline: `99941bf4230ac1c92ad265094fdabfcb21588621`.
Terminal V4: `a7563bd182940c294979f164f079b25e31c9add6`.

`sh ci/check-terminal-v4-client.sh PATH_TO_PINNED_TERMINAL` checks the
Terminal checkout and source blobs, compiles the actual `arcum-infra`
crate, and links it to the V2 lab client fixture. The read-only adapter
implements Terminal's existing `v1::Capabilities` trait. Its fixture
maps one exact Terminal device scope to one registered Mini Horizon
application client. Changing the Ship, resource, device or generation
returns a denial. The approved scope returns the native capability
candidate. Discovery remains available when the fixture withdraws the
operation grant, and required binding preparation returns a denial.

The fixture also verifies that the actual Terminal compatibility
selector refuses the Mini Horizon path as unqualified. It uses synthetic
app evidence and grants from the existing V2 test harness. The real pilot
still needs a trusted Terminal enrollment and live Ship authority,
a qualified app-facing adapter and the corresponding Terminal composition.

Executed in the disposable local workspace:

- Rust 1.89.0: the pinned Terminal client contract test passed.
- Rust 1.85.0: `sh ci/check.sh` passed formatting, Clippy, 51 tests and
  locked release.
