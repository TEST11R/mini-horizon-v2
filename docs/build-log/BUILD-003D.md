# Build 3 follow-up: require live capability dependencies at binding use

Parent: `d9e91174b3101834e78aefd04a022e27dd1baa1f`.

An app's directly requested capability now needs its planned dependencies
to have an enabled, healthy, qualified provider in the same tenant, both
when binding and when revalidating the binding. Metadata alone is not
enough. A dependency is not an application operation grant: requested
operations still require exact binding and explicit authority, and the app
cannot bind an undeclared dependency.

Rust 1.85.0 `sh -x ci/check.sh`: format, Clippy, 41 tests and release passed.
The regression refuses a healthy root with unavailable prerequisite,
permits the authorized root after prerequisite activation, refuses an
undeclared dependency operation, and invalidates the root binding when
the prerequisite loses health. No remote provider or canonical authority
was run.
