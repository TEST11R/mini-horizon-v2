//! Explicit local, read-only diagnostic. Never enables ANP networking.
//! AI work, NOT RELEASE, not independently reviewed by a human specialist.

use mini_horizon_anp_control::v2_boundary::observe_v2_control;

fn main() -> std::process::ExitCode {
    match observe_v2_control() {
        Ok(e) => {
            println!(
                concat!(
                    "{{\"linked_revision\":\"{}\",\"canonical_ready\":{},",
                    "\"linked\":{},\"draft_control_in_process\":{},",
                    "\"transport_opened\":{},\"identity_binding_frozen\":{},",
                    "\"proof_reviewed\":{},\"remote_route_ready\":{},",
                    "\"default_placement\":\"native_host\"}}"
                ),
                e.linked.commit,
                e.linked.anp_ready_constant,
                e.linked.linked_in_this_workspace,
                e.linked.draft_control_in_process,
                e.draft.transport_opened,
                e.draft.identity_binding_frozen,
                e.draft.proof_reviewed,
                e.remote_route_ready
            );
            std::process::ExitCode::SUCCESS
        }
        Err(_) => {
            eprintln!("canonical ANP control evidence unavailable; remote route is closed");
            std::process::ExitCode::FAILURE
        }
    }
}
