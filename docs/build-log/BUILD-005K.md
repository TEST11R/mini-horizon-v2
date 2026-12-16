# Build 5 follow-up: scope health supervision and reclaim removed stages

Parent: `9df709d5c6bb5de2b24f63101b36300d4326a4cd`.

A health supervisor is bound to one quarantine and a bounded candidate
budget. It releases slots only when the exact installation has been
removed or explicitly withdrawn. A foreign quarantine cannot prepare,
inspect or reclaim this supervisor's records. Still-staged candidates are
not evicted, and reclaimed slots do not preserve old observations.

Rust 1.85.0 `sh -x ci/check.sh`: format, Clippy, 51 tests (zero failed or
ignored) and locked offline release passed. The lifecycle regression fills
a one-slot supervisor, proves foreign reclamation cannot open a slot, removes
the exact installation, and then admits a different signed staged candidate
to health preparation. It does not launch or qualify a provider.
