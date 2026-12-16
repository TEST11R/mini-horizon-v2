# Build 6: prove guarded native write races have one exact receipt

At the pinned native SSDB `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`
on disposable Cloud, two writers loaded with the same guarded V2
row revision try distinct request IDs against the same encrypted
file. They synchronize at a barrier. Exactly one publishes version
2. The contender sees a busy native lock or a conflict, and its
exact retry after reopen conflicts. The winning request replays its
same receipt without advancing storage. Altering the winning
request's mutation fails. A fresh row matches exactly the winning
request; the losing proposal cannot be confirmed with that receipt.

- `ci/fixtures/ssdb_storage_recovery.rs` tested blob `0236c56fbc90cea7cb13cfcb02b9cddc4cfe6064`,
  SHA-256 `682fbe681390cea125a9cd1f859ee9ce57ddd101057ea05da73d7ea813a5eff6`.
- `rustfmt +1.85.0 --edition 2024 --config skip_children=true --check` passed.
  The fixture's modules are placed by the real native check.
- `sh ci/check-ssdb-storage.sh PATH_TO_PINNED_SSDB --crash` with Rust
  1.89.0, lockfile and offline registry, Git stubbed. Exit 0:
  20 file-backed integration tests, including five V2 tests, and
  four crash tests. The concurrency case further passed 32 isolated
  exact reruns from the same built test binary.
- No enrolled SSDB socket service, deployment, or GitHub Actions run.
  The read and CAS are real; the upstream evidence for effect closure
  is a fixture. This does not qualify a protected append-only witness
  or the real Terminal pilot. The VPS was not used for these tests.
