# Build 3: atomic resource policy installation

The trusted embedding may install a bounded group of resource rules for
one tenant. A rejected group changes no rules. Valid groups remain
monotonic and repeated existing rules do not consume capacity.
The previous single-rule entry point delegates to the same validation.
This affects which operations require an exact resource grant, not who
may receive a grant or where an operation runs.

On srv22075 with Rust 1.85.0, `sh ci/check.sh` exited 0: format, strict
Clippy, **59 tests across 12 suites**, and locked offline release passed.
`resource_policy_groups_are_atomic_at_capacity_and_tenant_scoped` passed
empty, duplicate, oversized, tenant isolation, all-or-nothing capacity,
existing-rule retention, and idempotent repeat checks. Source blob
`485707594aa3fa3d607fcd24cc9249c6f1b037da` matched VPS bytes.

The separately documented two-directory reproducibility proof was on
the preceding a87c004 core source. This build is a new locked release,
not a fresh pairwise comparison. No policy was installed in a live
service; no Terminal enrollment or deployment was exercised.
