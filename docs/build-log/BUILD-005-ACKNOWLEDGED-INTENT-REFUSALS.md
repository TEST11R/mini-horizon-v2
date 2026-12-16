# Build 5: preserve the acknowledged audit intent on a refused handoff

The pre-spawn boundary already recorded exact installation intent
before its fresh publisher/authority rechecks, but some post-record
errors did not tell the trusted caller which intent was acknowledged.
`LaunchError::RefusedAfterIntent` now reports the exact intent and
reason without invoking the image backend. `acknowledged_intent()`
also covers the existing post-record deadline case. A returned intent
does not imply the image was handed off, resumed, authorized to retry,
or that a particular deployment worked. Pre-record errors are unchanged.

- `src/provider_package/launch.rs` blob `3e93b71736a28bccdc1d419b08471de82330075d`, and
  `examples/provider_peer_lab.rs` blob `ce371913a9e86c2a4306c1e24df194e3cb4a8681`.
- srv22075, `sh ci/check.sh`, Rust 1.85.0:
  formatting, strict Clippy, 68 tests across 12 suites and locked
  offline release passed. The refusal unit test exercises actual
  package verification and sealing, synthetic audit and authority,
  and no provider process. The example compiles with receipt checks.
- Separately, pinned Terminal `a7563bd182940c294979f164f079b25e31c9add6`
  exact source export, `--source-export --all-tests`, Rust 1.89.0 on
  srv22075: all 18 passed, none filtered, for V2 `0230f5c7e59bffa0077bcf5cb0c7622f7dc95e61`.
- No GitHub Actions, provider execution, enrolled storage or live
  Terminal pilot. A real signed local SSDB sink is a separate
  integration check, and strict provider isolation is still pending.
