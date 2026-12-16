# Build 8: exact Terminal device scope through the native lab lifecycle

The pinned Terminal v1 Workloads trait is used for start and cancel.
Its typed DeviceScope is resolved to the lab resource for scoped
submission, start and incremental progress. Unscoped driver calls and
the neighboring device fail; a revoked resource grant blocks the
existing handle's progress and cancellation. The trusted host can
clean up the inert arithmetic attempt. This still uses a lab-only
identity and grant, not Terminal app enrollment or the production
file/console route. Terminal's selector remains unqualified.

On srv22075, fixture formatting passed. Rust 1.89.0
`sh ci/check-terminal-v4-client.sh PATH_TO_PINNED_EXPORT --source-export`
passed all three selected Terminal contract tests (10 unrelated tests
filtered), entirely offline and with Git stubbed to fail. Exact
upstream three-file export: `a7563bd182940c294979f164f079b25e31c9add6`.
Tested fixture blob `0cc50bbb488b3f8f12dd444ca4b08d0d0577dd4b`.
