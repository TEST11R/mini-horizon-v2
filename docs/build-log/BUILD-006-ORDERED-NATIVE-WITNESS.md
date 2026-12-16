# Build 6: an ordered native witness for an exact V2 dispatch

Pinned native SSDB `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`,
disposable Dot Cloud (not srv22075). The new V2 fixture writes a
typed append-only witness row with the native
`TableTransaction::commit_scoped_append_once`. It covers the
exact synthetic dispatch digest, task, attempt, row revision and
current epoch. The exact scope, sequence and payload replay only
their old receipt, without another commit. Wrong delegation,
changed bytes and withdrawn authority fail. Ordinary typed
update/delete cannot replace the witness. A fresh checked witness
and separate synthetic closure allow only the exact guarded native
terminal CAS, whose result is separately confirmed using fresh
native storage evidence. The test fixture is not a product format.

- `ci/fixtures/ssdb_storage_recovery.rs` exact blob `ccbaae0a1702636af5b990a9579279cde7011397`,
  SHA-256 `a80748cab9c0e23142753e8703b21b8c75634b55409fc4a0959e69f5813832cd`.
- `rustfmt +1.85.0 --edition 2024 --config skip_children=true --check` passed.
- `sh ci/check-ssdb-storage.sh PATH_TO_PINNED_SSDB --crash`,
  Rust 1.89.0 locked offline and Git stubbed: exit 0, 21 native
  integrations and four child-only crash matrices, 25 selected.
- No real external effect, enrolled SSDB service or V2 deployment.

The pinned Reception source exposes `ReadOffice::append_ordered_local`:
a signed exact-frame operation with typed policy, stream membership,
release fencing and custody checks. Native test authority here is
synthetic. Review and qualify that existing signed route separately;
do not equate generic enrolled writes or a generation alone with
protected commit evidence. No alternative on the pinned client/TLS
path was established.
