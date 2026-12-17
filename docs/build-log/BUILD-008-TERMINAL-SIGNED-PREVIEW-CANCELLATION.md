# Build 8: Terminal signed short-preview cancellation

Base `929c6e0da015383eb7d55e35cf4ee8821a3141b9`. Exact changed fixture `ci/fixtures/terminal_verified_capture.rs`: Git blob `62de637d2f8b425da24db36a55ef14ca6c23a75a`, SHA256 `78cc9030219d29f4a406c3fff874cd59f03b29e5a95b9039385b5232e5145f06`.

The pinned Terminal fixture now checks cancellation of one locally admitted verified short preview. The local reservation is released, its old completion is stale, and an identical resubmission still sees Cancelled and no bytes. The already obtained capture is reused inside the fixture; no second request is sent to a Terminal server.

On srv22075, Rust 1.89.0 `sh ci/check-terminal-read-evidence.sh <pinned-terminal-source> --all-modes` ran locked, offline and with Git disabled: 21 source files verified, both default in-memory and connector file-observation modes passed their two selected tests, exit 0. This is not live enrollment, independent remote cancellation, or provider qualification.

Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-terminal-cancelled-preview`; logs `.build-tools/ci-dot-terminal-cancelled-preview/{output,exit}`. The cancellation scenario extends `terminal_signed_short_and_empty_replies_are_previews_without_eof_claim`; the exact-dispatch signed read test is unchanged. No production file or authority adapter was changed.
