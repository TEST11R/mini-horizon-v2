# Attach the current installed application registration

The runtime can attach an existing application identity and its installed deployment revision without re-enrolling it or issuing an operation grant. The app proof is authenticated, then a trusted adapter must obtain its current active registration. It must match the independent expected pin and the exact app, version and manifest fingerprint. Imported entries recheck the installed authority whenever the runtime verifies the current app; a stale, disappeared or revoked registration is not carried forward. They cannot be replaced locally. Existing in-memory registration behaves as before.

Rust 1.85.0 on Linux: `sh ci/check.sh` passed formatting, strict Clippy, 92 tests across 13 suites, and the locked offline optimized build. Three new cases covered stale/incorrect/duplicate pins, authority change and revocation, and the absence of operation permission despite a valid installed registration.

No production backend is selected by this API. The embedding must provide the real installed authority and separate current scoped operation grants. This does not establish Terminal normal startup or a live cross-host read.
