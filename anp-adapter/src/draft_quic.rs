//! Explicit diagnostic control-only composition of the canonical pinned
//! QUIC endpoint with Mini Horizon's current signed discovery and topology.
//! This does not change remote_transport(), authorize application execution,
//! carry application data, or claim ANP_READY.
use super::{
    Destination, EndpointId, TransportKind,
    peer_control::{Observation, PeerControl},
};
use anp_core::{
    control_channel::DraftControl,
    control_lifecycle::Event,
    envelope::EnvelopeError,
    framing::Frame,
    local::{
        Clock,
        authorization::Authentication,
        keys::{KeyProvider, ProofVerifier},
    },
    transport::TransportError,
};
use anp_transport_quic::{DraftIdentity, DraftPinnedEndpoint, QuicChannel, TlsCredentials};
use std::{net::SocketAddr, sync::Arc};

// A release-gate change requires a separately reviewed integration.
const _: () = assert!(!anp_core::release_gate::ReleaseGate::ANP_READY);

#[derive(Debug)]
pub enum DraftPeerError {
    Discovery(EnvelopeError),
    Scope,
    Transport(TransportError),
}

/// Locally provisioned diagnostic identity, TLS and exact local loopback
/// bind. No address or identity is taken from application request data.
pub struct DraftProvisioning<P> {
    pub identity: Arc<DraftIdentity<P>>,
    pub tls: TlsCredentials,
    pub bind: SocketAddr,
    pub server_name: String,
}

/// Retain the actual endpoint and owned canonical control channel for the
/// connection lifetime. Neither unauthenticated socket nor raw channel is
/// exposed to Mini Horizon clients.
pub struct DraftPeerSession<P> {
    _endpoint: DraftPinnedEndpoint<P>,
    control: DraftControl<QuicChannel>,
    observation: Observation,
}

pub async fn connect<V, P>(
    peers: &PeerControl<V>,
    role: Destination,
    auth: Authentication<'_>,
    clock: &impl Clock,
    provision: DraftProvisioning<P>,
) -> Result<DraftPeerSession<P>, DraftPeerError>
where
    V: ProofVerifier,
    P: KeyProvider + Send + Sync + 'static,
{
    let observation = peers
        .observe(role, auth, clock)
        .map_err(DraftPeerError::Discovery)?;
    let proposal = &observation.proposal;
    if proposal.source.as_bytes() != &provision.identity.pin()
        || role == Destination::Local
        || !provision.bind.ip().is_loopback()
        || proposal.candidates.len() != 1
        || proposal.candidates[0].transport != TransportKind::Quic
        || !proposal.candidates[0].address.ip().is_loopback()
        || proposal.candidates[0].address.port() == 0
    {
        return Err(DraftPeerError::Scope);
    }
    let endpoint = DraftPinnedEndpoint::loopback_client(
        provision.bind,
        provision.tls,
        provision.identity,
        *proposal.target.as_bytes(),
    )
    .map_err(DraftPeerError::Transport)?;
    let control = endpoint
        .connect(proposal.candidates[0].address, &provision.server_name)
        .await
        .map_err(DraftPeerError::Transport)?;
    let mut session = DraftPeerSession {
        _endpoint: endpoint,
        control,
        observation,
    };
    session.current(peers, auth, clock)?;
    Ok(session)
}

impl<P: KeyProvider + Send + Sync + 'static> DraftPeerSession<P> {
    pub fn target(&self) -> EndpointId {
        self.observation.proposal.target
    }
    pub fn role(&self) -> Destination {
        self.observation.proposal.destination
    }
    pub fn is_closed(&self) -> bool {
        self.control.is_closed()
    }
    pub fn close(&mut self) {
        self.control.close();
    }
    fn current<V: ProofVerifier>(
        &mut self,
        peers: &PeerControl<V>,
        auth: Authentication<'_>,
        clock: &impl Clock,
    ) -> Result<(), DraftPeerError> {
        match peers.observe(self.role(), auth, clock) {
            Ok(current) if current == self.observation => Ok(()),
            Ok(_) => {
                self.close();
                Err(DraftPeerError::Scope)
            }
            Err(e) => {
                self.close();
                Err(DraftPeerError::Discovery(e))
            }
        }
    }
    /// Canonical Frame/Event only. Open/Decision are observations and never
    /// a Mini Horizon execution grant. Recheck discovery on every exchange.
    pub async fn send<V: ProofVerifier>(
        &mut self,
        peers: &PeerControl<V>,
        auth: Authentication<'_>,
        clock: &impl Clock,
        frame: &Frame,
    ) -> Result<Event, DraftPeerError> {
        self.current(peers, auth, clock)?;
        let result = self
            .control
            .send(frame)
            .await
            .map_err(DraftPeerError::Transport)?;
        self.current(peers, auth, clock)?;
        Ok(result)
    }
    pub async fn receive<V: ProofVerifier>(
        &mut self,
        peers: &PeerControl<V>,
        auth: Authentication<'_>,
        clock: &impl Clock,
    ) -> Result<(Frame, Event), DraftPeerError> {
        self.current(peers, auth, clock)?;
        let result = self
            .control
            .receive()
            .await
            .map_err(DraftPeerError::Transport)?;
        self.current(peers, auth, clock)?;
        Ok(result)
    }
}
