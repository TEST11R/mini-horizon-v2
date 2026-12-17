# Canonical SSDB restore activation drill

The locked, offline Rust 1.89 `ci/check-ssdb-service.sh <pinned-source> --live` run exited 0 on Linux. The runner verified 190 source files at canonical SSDB revision `8cf908cdb58191fc8eaae2d98c18da84b4f1ba90`. Both protocol parity checks passed; the live-service suite passed six tests with two strict-provider isolation tests explicitly ignored. The V2 baseline was `1f338814ea45b70cada3ac40a8ae2b4adc38327f` plus this commit's fixture change.

- The enrolled client's atomic commit puts witness and task rows in ascending order, as the canonical wire encoder requires. A colliding witness insert reaches the service and is rejected without rewriting the task.
- A disposable restore was prepared while the backup matched the verified source generation. After the source committed the completion marker, the ordinary restore command refused the now-stale backup and reconnect to that rejected destination failed. Activating the already prepared image produced a newer epoch. The prior queued operation could not be dispatched again.
- This is not proof that an ordinary restore can recover an arbitrarily old backup, that production recovery witnesses are append-only, or that strict provider isolation is qualified. No production service or data was used.
