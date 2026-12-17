# Installed registration postcheck — 85e59fb

The native V2 binding and admission path now confirms the already
authenticated installed registration after a separate exact resource
grant lookup. A changed installed registration is insufficient to return
a new binding or admit a task. The confirmation does not re-submit the
caller proof, and it does not turn the exact lookup into an app-wide grant.
This is an additional fail-closed check, not an atomic transaction across
independent Auth and SSDB authorities.

## Verified offline build

The three changed source/test blobs and the pinned manifest, lock, gate
and other build inputs were verified before publishing the source commit
`85e59fbfc6960231ee555370db27a3924c13bee3`. The unchanged stock `sh ci/check.sh` passed on Rust/Cargo
1.85.0 with locked offline dependencies:

- formatting;
- strict Clippy, all targets and features;
- 105 Rust tests over 16 targets, with zero failures or skips;
- optimized release build.

The new regression uses local inert authority data and checks refusal
before native task allocation. No credential or host action is involved.
Build-input manifest SHA-256:
`4a154cf54b7002a82383548af117f24a2ada446c0ebb283712d6a0e15638fba7`.
Full gate log SHA-256:
`f46422694af47433b4b47faf7dcfd6b9c6cfb8d759fa944c44a4ca39f7d6f44a`.
Optimized library SHA-256:
`3bad7fac60be4efae3ad2b7b563424d03f0b8e781854063c61c91664a6c71c47`.

The signed Terminal b459 lab bundle still carries its independently
pinned SDK bytes. This V2 build does not repin that bundle, qualify a
standalone signed host installer, or prove live READY or cross-server
FileRead. No service or deployment was performed.
