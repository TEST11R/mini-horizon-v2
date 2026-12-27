//! AI work, NOT RELEASE, not independently reviewed by a human specialist.
//! Explicit trusted diagnostic, not an application-facing grant or data plane.

use crate::{AnpInspection, DraftError, DraftStop, exchange_until_unreviewed_proof, inspection};
use mini_horizon_v2::Placement;

/// Evidence from the actual linked canonical gate and the recovered
/// in-process draft. The V2 placement remains NativeHost; neither the
/// user's enabled preference nor a future compile-time gate alone opens
/// a peer route.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct V2AnpControlObservation {
    pub linked: AnpInspection,
    pub draft: DraftStop,
    pub placement: Placement,
    pub remote_route_ready: bool,
}

/// Deliberately fails closed if the pinned upstream review state changes.
/// Such a change requires new transport/authority qualification; this
/// diagnostic never opens networking.
pub fn observe_v2_control() -> Result<V2AnpControlObservation, DraftError> {
    let linked = inspection();
    if linked.anp_ready_constant {
        return Err(DraftError::Unexpected);
    }
    let draft = exchange_until_unreviewed_proof()?;
    if draft.transport_opened
        || draft.anp_ready
        || draft.proof_reviewed
        || draft.identity_binding_frozen
    {
        return Err(DraftError::Unexpected);
    }
    Ok(V2AnpControlObservation {
        linked,
        draft,
        placement: Placement::default(),
        remote_route_ready: false,
    })
}
