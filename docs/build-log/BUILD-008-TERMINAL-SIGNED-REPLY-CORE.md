# Build 8: Terminal signed-reply evidence

Tested on srv22075 from V2 parent `5d2d2635f90f945a67feb90d60add666c252b5f6` and exact Terminal domain
source `92ffdabcaead4c0172edfb9be6ee4271f1671717` (21 verified files).
The isolated lock contains 64 entries from the original product dependency
closure, with no new or changed package identities/checksums. Registry
artifacts were cached beforehand. Both checks ran with Git disabled and
locked offline Rust 1.89.0. No GitHub Actions or production service used.

- The upstream `arcum-domain` library passed 50 tests.
- The separate composition passed one selected test. The portable
  `sh ci/check-terminal-read-evidence.sh PATH_TO_PINNED_TERMINAL` run passed
  the same single test (exit 0), independently of the development runner.
- A signed lease and exact signed read reply authorize an in-memory 4-byte
  result at offset 4096 only for the exact current dispatch. A wrong request,
  a different member, expired or withdrawn authority, a short pinned result,
  and tampered bytes are rejected.
- The file version observation and V2 application grant are test inputs.
  No filesystem read, socket, service activation, device contact, real
  enrollment, or production selector was involved.

Portable run logs: `.build-tools/ci-dot-portable-terminal-real-result/{output,exit}`.
Upstream test logs: `.build-tools/ci-dot-terminal-domain-pin/{output,exit}`.
