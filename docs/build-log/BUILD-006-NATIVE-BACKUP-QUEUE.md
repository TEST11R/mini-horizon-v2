# Build 6: native encrypted backup before task completion

The fixture uses the pinned native SSDB file engine to export a real
encrypted checkpoint of an inert queued task. It commits terminal
metadata and a marker *after* the checkpoint. It restores the backup
under a new key and epoch, reads the historical queued revision and
missing marker, and verifies the actual V2 recovery planner refuses
to propose any queued fence. The original completed state is checked
separately and remained intact. The fixture never resubmits the task
or runs external work.

- Fixture rustfmt passed on srv22075, exact staged blob
  `a337ae1ee74d23f995196e3cac8fd3c4d11c365c`.
- Permitted disposable cloud fallback used Rust 1.89.0, a Git stub,
  and the checked 68-file SSDB storage subset for
  `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`.
  The initial offline check found uncached pinned public packages.
  The harness's explicit `--fetch` option populated those packages
  using its unchanged lock; its test phase used `--locked --offline`.
- 19 real file-backed tests across five suites passed, including
  `actual_historical_backup_does_not_admit_post_checkpoint_task_again`.
  No listener, production storage, or isolated provider was started.

The enrolled socket-client restore case is separate and still unrun.
Protected storage custody and current product Terminal authority are
not implied by the file-backed pass.
