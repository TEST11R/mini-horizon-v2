# Offline lab staging with real Terminal V4 binaries

On Linux with Rust 1.89.0 and the locked offline source cache, the V2 consumer build at Terminal review revision `457ba228b1eb48098a5f30a03fbebd0cba31ecdb` built and reported `arcum-operations 4.2.3`. The optimized Operations executable SHA-256 was `3afabcb16054df094768550982e1e82c81c4e2cf2f0e9fc84c5bfa71e0423a30`. The workspace companions and the exact SSDB CLI at engine revision `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90` built offline, including the connector with its Horizon feature.

Seven real executables were signed with a disposable lab key, staged under a fresh prefix and verified. The wrong Terminal version was rejected, and the signing key was removed. The signed Terminal manifest SHA-256 for this run was `5cae9a7d49d47e5f73cfe4ef35c46a1937e7a3b8f88f0a08e4c6c128e99ee3e8`. No service was started.

The separate signed Mini Horizon SDK install (`0.1.0`, SHA-256 `54559c71c984816bb15c6185be6952d544e082af1828bcf4311013e74393f0ae`) and the real Terminal stage both verified with `tools/verify_offline_pair.py --terminal-verifier-revision 457ba228b1eb48098a5f30a03fbebd0cba31ecdb`. Choosing the older verifier revision for the new verifier files, or changing a selected verifier module, was refused without a success report. Both verifier modules are pinned as one pair before either is imported.

This proves offline build and staging, not production signing, runtime enrollment, or an authorized cross-host operation. The independently signed bundles do not by themselves attest which SDK was used by the Terminal build; that relationship is backed here by the separately checked build input and lockfile.
