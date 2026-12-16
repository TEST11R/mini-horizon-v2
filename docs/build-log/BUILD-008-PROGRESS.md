# Build 8: pinned Terminal workload polling in the lab

The fixture implements the real Terminal v1 `Workloads` start/cancel
trait over the inert native arithmetic task. V2 progress polling is an
additional lab adapter call, not a method in the Terminal trait or a
feature of a deployed Terminal build. The callback uses a synthetic grant;
it does not replace Terminal enrollment or Ship authority.

On srv22075 with Rust 1.89.0 and Git stubbed to fail:

```sh
sh ci/check-terminal-v4-client.sh PATH_TO_PINNED_EXPORT --source-export
```

The Rust contract and two manifest inputs matched the export pinned to
`a7563bd182940c294979f164f079b25e31c9add6`. The contract source is also
byte-identical at Terminal integration revision
`92ffdabcaead4c0172edfb9be6ee4271f1671717`; the manifests differ. This is
not a build of that newer Terminal workspace. Fixture rustfmt passed.

All three selected Terminal contract tests passed (10 unrelated tests
filtered). The new test observes Queued and then just Started, rejects a
wrong lab Ship at submit, denies polling and cancellation after grant
revocation, and verifies that trusted host cleanup releases the inert
attempt. The production selector still rejects Mini Horizon.

Next: prove the real Terminal product path using authentic app enrollment
and a current exact Ship grant. Do not enable the selector on lab evidence.

## Fresh two-directory reproducibility follow-up

Verified on srv22075 against the staged source for `a87c004` using
Rust 1.85.0 and `sh ci/check-reproducible.sh`. The check rebuilt two
fresh trees at different depths, offline and locked, and exited 0
only after byte comparison of both artifacts. Matching SHA-256 values:

- `libmini_horizon_v2.rlib`: `c7b80e6777778ca1a44390390e9540f9a829837ebc0919028464ba5827fe77e3`
- `examples/provider_peer_lab`: `5b088811b9c0cafe71ce6072bbbf6c074b7e66bb87b9dc4c33ac921700461ce2`

This is fresh reproducibility evidence for that core source and
check, not an installer signature, provider launch or deployment.
