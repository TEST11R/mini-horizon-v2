# Build 0C — work from the development volume without a network Git dependency

Tested runtime source: `0ec62352e4f244f26cde7c5c254a0643433d310e`.

The registered Fleet route reached srv22075. The server's direct Git fetch
did not complete, so the exact branch objects were delivered through Fleet
and verified locally. The separate worktree at
`/mnt/arcum-lab/mini-horizon-v2/source-0ec6235` matched all 134 tracked files.
The original clean `source` worktree was kept intact. Development and
builds now use the files on the VPS; no direct Git fetch or cloud CI is
required to build.

Rust 1.85.0 formatted, linted and passed all 52 V2 tests on srv22075.
The overall first job timed out only at the final optimized build. The
release-only run, `cargo +1.85.0 build --locked --offline --release`,
then passed without rerunning the tests. Library SHA-256:
`2102aa5db3674156f9b8ff8c46de75451c2310a82f05331767238056bbdcc61e`.

The new `ci/check-development-layout.sh` checks the actual project volume,
physical paths, source boundary, free space and workspace Rust tools. It
uses neither Git nor a network and does not build or start a provider.
The same script passed on srv22075 and rejected both the root-backed
`/tmp` directory and a Cargo cache symlink into it. Its tested SHA-256
was `3836abc543a7156c04c8501ee1a8be05529775e74c8e75f6a34bc18ad49e5d08`.
All targets, temp files and logs stay on the large data mount; the root
filesystem was 98% full in the observed check.

This does not change the strict provider isolation gate, prove the live
Terminal V4 pilot or qualify production SSDB witness custody.
