# Upstream provenance

The source files in vendor/mh-amf/src/ are copied without code changes from:

- Repository: TEST11R/mini-horizon
- Commit: 8c6eac00625513edde083085932838b2d23b0104
- src/lib.rs SHA-256: c8daac3b14bfcef29063cb31f654d6473d5d487c17a64e96438df1e14084c102
- src/workflow.rs SHA-256: 9ccd253232ac6e3f10e3764cf9d509475f450aa4c5299fb1d0f0dd3eb686c398

Only the package manifest is isolated from the original workspace. Its four canonical AMF dependencies remain pinned to TEST11R/arcum-amf commit a71d5aa57d01c752aba6074050e9cb1c13415643. The purpose is to build the actual mh-amf wrapper without resolving unrelated workspace members such as ANP. Do not modify the copied wrapper APIs independently; update from the pinned upstream source and review any change.
