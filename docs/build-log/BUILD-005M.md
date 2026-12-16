# Build 5M — supervise the exact quarantined lab fixture

Baseline: `3a9e77f752caafcc9a054842fc92ed52d612f59b`.

The combined Linux lab probe signs the checked-in static fixture with a
fixed public test vector. It stages the package through the quarantine,
reverifies it, and materializes the verified bytes in the private lab
directory for the existing strict Bubblewrap launch. The supervisor binds
the quarantine installation and Bubblewrap's reported child PID to the
kernel-authenticated health channel.

The running fixture rejects an attach attempted with the parent PID,
completes the supervised health exchange, and waits for the channel to
close. Removing the stage and staging identical bytes gives a new
installation. The supervisor rejects the old channel as stale and closes
it without sending another probe. The child observes EOF and exits cleanly.

The fixed signing vector and file materialization are lab-only. The next
runtime gate is explicit launch authorization and executable custody for
approved packages. Durable recovery integration and the Terminal V4
application-client pilot remain open.

Disposable local Linux with Rust 1.85.0 and Bubblewrap 0.12.0 passed
`sh ci/check.sh` (format, Clippy, 51 tests and locked release), both
unchanged standalone probes, the combined supervised probe, and two-path
release reproducibility. The srv22075 result remains as recorded in Build 6M.
