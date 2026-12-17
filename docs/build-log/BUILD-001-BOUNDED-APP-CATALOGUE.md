# Build 1: bounded App Catalogue identities

Base `05c6007af572cdc3562e5b797665de656c06060a`.

The in-memory App Catalogue holds at most 256 identity records per tenant and 4,096 in total, including fenced identities. A new identity at capacity fails explicitly without altering existing records. Duplicate registration stays a duplicate; replacing an existing record advances its revision without consuming another slot. Registration grants no operation access.

On srv22075, Rust 1.85.0 `sh ci/check.sh` passed with locked offline dependencies and Git disabled: formatting, strict Clippy, 80 tests across 12 suites, and optimized release. The new regression filled both limits and checked that the original tenant could still replace an existing record while another tenant retained its own revision. Regression: `app_catalogue_caps_new_records_without_blocking_scoped_replacements`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-bounded-client-catalogue`, logs `.build-tools/ci-dot-bounded-client-catalogue/{output,exit}`. Capability/provider registries, native authority and deployed services were not changed. A pilot still requires canonical live enrollment and authority.

Exact Git blobs:
- `src/registry.rs`: `06fed075b02c098e93577ac7e17b1aa453049029`
- `tests/registries.rs`: `bf05d78a68bd9ad0b59c8877d0f80f52c8be4e4a`
