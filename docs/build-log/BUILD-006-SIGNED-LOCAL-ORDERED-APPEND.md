# Build 6: signed local ordered-append qualification

The canonical SSDB `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`
file-only tests now have a named V2 entry point. It independently
checks all 190 source file pins, locks Rust/Cargo to 1.89.0,
builds offline, and refuses to count a zero-test name match.

`sh ci/check-ssdb-ordered-local.sh PATH_TO_EXACT_SSDB_SOURCE` on the
disposable Dot Cloud fallback, with Git stubbed, exited 0:
- Authority: exact ordered-append digest is distinct from generic
  writes and binds the canonical row. One selected passed.
- Reception intake: the actual signed local ordered append and
  read route preserves typed stream membership across reopening;
  revocation prevents future key release/reads and an authorized
  writer's replay cannot continue after its membership is revoked.
  One selected passed. No socket, listener or enrolled wire test ran.

`sh -n` passed and missing input exited 2. The first runner
attempt used an unqualified module prefix and selected zero tests;
the harness refused it. Corrected exact path passed both cases.
Exact blob `b8d336ab66f494bf3774bfff292b70a4beeded9e`, SHA-256
`352dabd759457726452ae6aa11a9a66fe992eea6dc35f991e19665c29bb749e3`.
No GitHub Actions or production activation. Current native V2
witness is still a fixture; separately prove actual application
authority, durable closure, and any future enrolled wire support.
