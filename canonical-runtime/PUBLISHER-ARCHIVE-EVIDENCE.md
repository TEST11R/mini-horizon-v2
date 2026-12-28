# Native publisher archive rehearsal

AI work, NOT RELEASE, not independently reviewed by a human specialist.

ERA ARM64, Rust 1.89, qualified SSDB CLI ce5cd4d24075b15bf8ed31f5d31f8fbb276b654d89f3cbecfeb65867f7ab5174. Disposable distinct enrollment, original wake maximum 100 and records 64. No live DB, secrets or serving changes.

Run with `AMF_LAB_SCENARIO=publisher-archive` and the existing pinned native runner. Two synthetic owner-signed exact manifest approvals are verified, a canonical archive is taken, the original approval is removed while the other remains current, and an attempted later restore of the archived approval must be refused. Current runtime reopens and confirms the original approval remains absent and control positive.

Actual three phases passed (0.51 s, 0.41 s, 0.14 s). Restore rejected with "backup manifest or ciphertext failed verification"; archive hash unchanged. No stale archive serving attempted. Full canonical runtime: 15 passed, one opt-in test ignored in normal suite but run in all three phases. Formatting, strict all-target Clippy and optimized build passed.

This is a native same-instance stale-archive refusal and current-state readback, not a guarantee against externally replayed complete database images or independent trusted-storage rollback. Full installed Gateway recovery and production qualification remain open.
