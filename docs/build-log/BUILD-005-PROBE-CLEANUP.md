# Build 5: generation-fenced health probe cleanup

The trusted supervisor can withdraw the exact pending probe ticket or
close the exact attached health channel. A delayed cleanup using a
superseded ticket or a ticket issued by another supervisor cannot
withdraw its replacement, even for the same installation. The
stage-wide trusted administrative withdrawal is unchanged.
This does not stop, enable, invoke or qualify the provider process.

On srv22075 Rust 1.85.0 `sh ci/check.sh` exited 0: formatting, strict
Clippy, 62 tests across 12 suites and locked offline release passed.
The expanded `health_custody_requires_current_stage_generation_and_trust`
test exercises delayed cleanup and immediate EOF on an exact health
channel close. `removed_stages_release_only_their_own_supervisor_capacity`
also proves superseded and foreign tickets cannot reclaim capacity.
Only local health fixture sockets were used. No isolated provider,
SSDB service, Terminal enrollment or deployment ran.
