//! In-process use of canonical ANP draft control.
//!
//! `PreAuthNegotiation`, framing, and the construction-2 pin are `anp-core`.
//! This module does not implement a frame codec, a signature, or a transport.
//! Structural public-key bytes are length-correct inputs to the upstream pin
//! function. They are not generated identities and they are not reviewed.
//! `Ready` before a reviewed proof closes the exchange. No socket is opened.

use anp_core::framing::{Frame, FrameType, Suite, WireError};
use anp_core::identity::{
    IDENTITY_REVIEW, construction2_endpoint_pin, identity_binding_pending_review, secret_bytes_eq,
};
use anp_core::local::keys::{KeyAlgorithm, PublicKey};
use anp_core::negotiation::{PreAuthNegotiation, PreAuthState};
use anp_core::release_gate::ReleaseGate;
use anp_core::transport::TransportError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DraftError {
    Pin,
    Wire,
    Unexpected,
    IdentityUnreviewed,
    TransportClosed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DraftStop {
    pub transport_opened: bool,
    pub anp_ready: bool,
    pub identity_binding_frozen: bool,
    pub proof_reviewed: bool,
}

/// Offer, Select, then an opaque proof. `Ready` is rejected because the
/// linked construction is still `unreviewed`. The data plane stays closed.
pub fn exchange_until_unreviewed_proof() -> Result<DraftStop, DraftError> {
    if !identity_binding_pending_review(IDENTITY_REVIEW) {
        return Err(DraftError::Unexpected);
    }
    let initiator_pin = structural_pin(0x11, 0x21)?;
    let responder_pin = structural_pin(0x31, 0x41)?;
    if initiator_pin == responder_pin || secret_bytes_eq(&initiator_pin, &responder_pin) {
        return Err(DraftError::Pin);
    }
    let (mut initiator, offer) =
        PreAuthNegotiation::initiator(initiator_pin).map_err(|_| DraftError::Wire)?;
    let mut responder = PreAuthNegotiation::responder(responder_pin);
    let select = responder
        .receive(&offer)
        .map_err(|_| DraftError::Unexpected)?
        .ok_or(DraftError::Unexpected)?;
    if initiator
        .receive(&select)
        .map_err(|_| DraftError::Unexpected)?
        .is_some()
    {
        return Err(DraftError::Unexpected);
    }
    if initiator.state() != PreAuthState::AwaitPeerProof
        || responder.state() != PreAuthState::AwaitPeerProof
        || initiator.peer_pin() != Some(responder_pin)
        || responder.peer_pin() != Some(initiator_pin)
    {
        return Err(DraftError::Unexpected);
    }
    let mut proof_payload = Vec::new();
    let marker = b"not-a-reviewed-proof";
    proof_payload.extend_from_slice(&(marker.len() as u32).to_be_bytes());
    proof_payload.extend_from_slice(marker);
    let proof =
        Frame::new(FrameType::IdentityProof, 0, &proof_payload).map_err(|_| DraftError::Wire)?;
    if initiator
        .receive(&proof)
        .map_err(|_| DraftError::Unexpected)?
        .is_some()
        || initiator.state() != PreAuthState::ProofUnverified
    {
        return Err(DraftError::Unexpected);
    }
    if accept_unreviewed_proof().is_ok() {
        return Err(DraftError::Unexpected);
    }
    let ready = Frame::new(FrameType::Ready, 0, &[]).map_err(|_| DraftError::Wire)?;
    match initiator.receive(&ready) {
        Err(TransportError::IdentityBindingPending) => {}
        _ => return Err(DraftError::Unexpected),
    }
    if initiator.state() != PreAuthState::Closed {
        return Err(DraftError::Unexpected);
    }
    if ReleaseGate::ANP_READY || ReleaseGate::IDENTITY_BINDING_FROZEN {
        return Err(DraftError::Unexpected);
    }
    Ok(DraftStop {
        transport_opened: false,
        anp_ready: ReleaseGate::ANP_READY,
        identity_binding_frozen: ReleaseGate::IDENTITY_BINDING_FROZEN,
        proof_reviewed: false,
    })
}

/// The linked identity construction is unreviewed. This does not call
/// `accept_verified_proof`.
pub const fn accept_unreviewed_proof() -> Result<(), DraftError> {
    Err(DraftError::IdentityUnreviewed)
}

/// `anp-transport-quic` is not linked. A later change to `ANP_READY` does not
/// make this function open a socket.
pub const fn open_data_plane() -> Result<(), DraftError> {
    Err(DraftError::TransportClosed)
}

pub fn truncated_frame_rejected() -> bool {
    Frame::decode_exact(&[0, 0, 0, 12]).is_err_and(|err| err == WireError::Truncated)
}

pub fn denied_primary_suite_is_rejected() -> bool {
    let mut admin = anp_core::floor::SecurityAdministration::draft();
    if admin.deny_suite(Suite::Primary as u16).is_err() {
        return false;
    }
    admin.admit(1, Suite::Primary as u16).is_err()
}

fn structural_pin(classical_byte: u8, post_quantum_byte: u8) -> Result<[u8; 48], DraftError> {
    let classical = PublicKey::new(KeyAlgorithm::Ed25519, vec![classical_byte; 32])
        .map_err(|_| DraftError::Pin)?;
    let post_quantum = PublicKey::new(KeyAlgorithm::MlDsa65, vec![post_quantum_byte; 1952])
        .map_err(|_| DraftError::Pin)?;
    construction2_endpoint_pin(&classical, &post_quantum).map_err(|_| DraftError::Pin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_draft_stops_before_an_unreviewed_ready() {
        let stop = exchange_until_unreviewed_proof().unwrap();
        assert!(!stop.transport_opened);
        assert!(!stop.anp_ready);
        assert!(!stop.identity_binding_frozen);
        assert!(!stop.proof_reviewed);
        assert_eq!(open_data_plane(), Err(DraftError::TransportClosed));
        assert!(truncated_frame_rejected());
        assert!(denied_primary_suite_is_rejected());
    }
}
