# Build 3: scoped provider disable and local cleanup

Base `f870b859bf800477b2dc73460f2562a7009ac151`.

The trusted local runtime can disable the exact current provider generation and release its older native reservations without replacing metadata. A stale disable leaves reservations untouched. With the same provider ID in two authenticated fixture tenants, disabling one leaves the other tenant's running task intact.

srv22075 locked offline Rust 1.85.0 `sh ci/check.sh`, Git disabled, exited 0: formatting, strict Clippy, 85 tests across 12 suites, and optimized release. The new test confirms exactly one released reservation, rejects stale completion, and observes result `31` from the unaffected tenant. No live provider process, authentication or remote shutdown was exercised. Test `disabling_a_provider_releases_only_its_tenants_native_reservations`. Stage `/mnt/arcum-lab/mini-horizon-v2/dot-build-scoped-provider-disable`, logs `.build-tools/ci-dot-scoped-provider-disable/{output,exit}`.

Exact Git blobs:
- `src/local_runtime.rs`: `8eccc6ee21275ac9fa7b3410abac25ed030aaa07`
- `tests/local_runtime.rs`: `a3ab59af9cf54f7945ab7fcc329cab037f69950e`
