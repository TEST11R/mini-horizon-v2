# Build 6H: exact SSDB enrollment pin for recovery requests

Parent: `807414c8a83f5b4913407600fbdc3e673b322b30`.

An equal restored epoch is insufficient to send a recovery mutation. The
typed fixture refuses an otherwise valid canonical libssdb endpoint when
the intended building, floor, flat, reception, principal, write delegation,
table, or policy epoch differs. It validates before producing any update
operation. A trusted recovery assignment, not the endpoint itself, must
supply the expected values outside the test fixture.

Rust 1.89.0 pinned-client check passed 13 tests (10 upstream plus three V2
fixtures), zero failed/ignored. Rust 1.85.0 V2 formatting, Clippy, 34 tests,
and release all passed. No new socket work or storage changes occurred.

Published: `30beab66a51bb8f98ab59c8b8b7a95658952062d`.
