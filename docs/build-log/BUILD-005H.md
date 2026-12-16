# Build 5H: supervised health bound to quarantined package custody

Parent: `db38aae830eb3a716d75f536d3a5b5e1500898ad`.

A trusted supervisor can prepare a health observation for the exact stage,
current publisher trust and expected local process credentials. The health
ticket is fenced to its supervisor, stage installation and observation
generation. Fresh trust and stage custody are verified both before and after
the response. Stale tickets, withdrawal, restaging, or revocation close the
health channel or prevent attach. There is no activation, provider operation,
or inference that a healthy response qualifies a process.

Local Rust 1.85.0, `sh -x ci/check.sh`: format, Clippy with warnings denied,
locked offline tests (30 passed; zero failed or ignored) and release passed.
The new test uses a real local socketpair, verifies exact stage generation,
positive signed-package health, rejection after revocation, and fencing after
restaging identical package coordinates. It does not start a child or establish
OS confinement.

Build 5 launch remains blocked: the current cloud host denied Bubblewrap's
private network setup and binding the separate child-probe Unix listener.
On an already authorized suitable Linux lab host, run the unchanged
`sh ci/check-provider-isolation.sh` and
`cargo run --locked --offline --example provider_peer_lab` before wiring a
launcher. Both are necessary but not sufficient: still verify process limits,
publisher/operation approval, upgrade/rollback and removal with a real sample.
Do not replace either failed probe with a weaker isolation setting.

Published: `630940bdfb4562c89334dd2d5666caf9c5186829`.
