use mini_horizon_anp_control::{
    ANP_COMMIT, DraftError, open_data_plane, v2_boundary::observe_v2_control,
};
use mini_horizon_v2::Placement;

#[test]
fn actual_canonical_control_stays_closed_and_v2_placement_stays_native() {
    let evidence = observe_v2_control().unwrap();
    assert_eq!(evidence.linked.commit, ANP_COMMIT);
    assert!(evidence.linked.linked_in_this_workspace);
    assert!(!evidence.linked.anp_ready_constant);
    assert!(!evidence.draft.proof_reviewed);
    assert!(!evidence.draft.transport_opened);
    assert_eq!(evidence.placement, Placement::NativeHost);
    assert!(!evidence.remote_route_ready);
    assert_eq!(open_data_plane(), Err(DraftError::TransportClosed));
}
