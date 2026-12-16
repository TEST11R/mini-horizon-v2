# Build 8: pinned Terminal snapshot preview

Objective: exercise the previously verified V2 native preview using the
pinned Terminal v1 workload interface, without paths or live authority.

On srv22075 at `dot-build-terminal-preview-eof-fix`, the verified
parent core was `bac420b3ff0b842836b18590dce0147e846688e6`. The only Rust change was to
`ci/fixtures/terminal_v4_client.rs`, exact tested blob `e632785faaa06f159c64b462ecc8b22ebfcca7c1`, SHA-256
`c36ad14bb2e76e73f97b8c48fff6d5a631d3d1987ce9e0305fbd0bf03359ee5f`.

- `rustfmt +1.85.0 --edition 2021 --check ci/fixtures/terminal_v4_client.rs` passed.
- Rust 1.89.0, `sh ci/check-terminal-v4-client.sh "$tools/ci-dot-008b/pinned-terminal" --source-export`:
  locked offline, Git stubbed, Terminal source pin
  `a7563bd182940c294979f164f079b25e31c9add6`.
  Exit 0; five selected passed, zero failed, 13 unrelated filtered,
  no warnings shown. The first invocation was 4 pass / 1 fail because
  a one-record lab queue could not retain three operation results.
  The fixture now gives them three records and still one execution
  slot. No core limits or authority checks changed.
- The exact core parent passed 67 tests, strict lint, formatting and
  locked release. No GitHub Actions run, deployment, or change to
  Terminal product code.

The browser-sized 32,768-byte request returns six trusted seed bytes,
then zero at exact EOF. Exact five-byte range, no premature output,
wrong-device denial and revocation stay tested. Preview result metadata
describes the complete lab capture, neither a product FileStat nor proof
of real filesystem EOF. The pinned Terminal selector remains unqualified.
Continue with verified reproducibility and the genuine app enrollment,
current resource authorization and trusted capture handoff; mock grants
cannot qualify the pilot.
